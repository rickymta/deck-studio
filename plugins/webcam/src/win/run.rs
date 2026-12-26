//! Puts the parts together while DeckStudio runs the plugin.

use std::io::{self, BufReader, Read, Write, stdin, stdout};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use deckstudio_plugin::{
    Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
};
use deckstudio_webcam_source::link::Key;
use serde_json::Value;

use super::camera::Camera;
use super::decoder::{Decoder, Graphics};
use super::pipe::Server;
use crate::app::{App, Out, TICK};
use crate::backlog::{Backlog, Job};
use crate::phone::PICTURE_HEADER;
use crate::preview::Request;
use crate::screen::Screen;
use crate::settings::Settings;

/// Until the camera is tried again, for example after the user allowed it in Settings.
const CAMERA_RETRY: Duration = Duration::from_secs(5);
/// DeckStudio waits 3 s for the plugin to end.
const REMOVE_CAMERA: Duration = Duration::from_secs(2);

enum Event {
    Host(Frame<HostMessage>),
    /// DeckStudio is gone.
    End,
    Camera(Result<(), String>),
    /// Somebody starts to look at the camera, or stops.
    Looks(bool),
    /// The decoder needs a key frame.
    Lost,
    /// The answer to a call.
    Reply(PluginMessage),
}

pub fn run() -> Result<(), String> {
    let key = Key::from_bytes(rand::random());
    serve(stdin(), stdout().lock(), key, Camera::new)
}

/// Runs until the end of `input`. What `make_camera` returns is the camera, until it is dropped.
pub fn serve<C>(
    input: impl Read + Send + 'static,
    mut out: impl Write,
    key: Key,
    make_camera: impl Fn(&Key) -> Result<C, String> + Send + 'static,
) -> Result<(), String> {
    let mut input = BufReader::with_capacity(256 * 1024, input);
    let data_dir = match read_frame(&mut input) {
        Ok(Some(Frame::Message(HostMessage::Hello {
            protocol: PROTOCOL,
            data_dir,
            ..
        }))) => PathBuf::from(data_dir),
        Ok(None) => return Ok(()),
        Ok(Some(_)) => {
            return Err("DeckStudio did not say hello, or has another version".to_owned());
        }
        Err(e) => return Err(format!("unreadable input: {e}")),
    };
    write_message(&mut out, &PluginMessage::Ready {}).map_err(|e| e.to_string())?;

    let (settings, error) = Settings::load(&data_dir);
    if let Some(e) = error {
        eprintln!("webcam settings could not be read, the defaults are used: {e}");
    }
    let (backlog, screen) = (Arc::<Backlog>::default(), Arc::<Screen>::default());
    let mut app = App::new(
        data_dir,
        settings,
        backlog.clone(),
        screen.clone(),
        Instant::now(),
    );
    // Short: when this thread is slow, DeckStudio notices it at stdin.
    let (events, incoming) = sync_channel(64);
    let previews = start_preview(screen.clone(), events.clone());
    let camera = match prepare(&key) {
        Ok(server) => Some(start_threads(
            server,
            backlog,
            screen,
            &events,
            move |stopped, tell| {
                keep_camera(|| make_camera(&key), stopped, tell);
            },
        )),
        Err(e) => {
            app.set_camera(Err(e));
            None
        }
    };
    thread::spawn(move || {
        loop {
            let event = match read_frame(&mut input) {
                Ok(Some(Frame::Message(HostMessage::Shutdown {})) | None) => Event::End,
                Ok(Some(frame)) => Event::Host(frame),
                Err(e) => {
                    eprintln!("unreadable input: {e}");
                    Event::End
                }
            };
            let end = matches!(event, Event::End);
            if events.send(event).is_err() || end {
                return;
            }
        }
    });

    let result = main_loop(&mut app, &incoming, &previews, &mut out).map_err(|e| e.to_string());
    if let Some((stop, removed)) = camera {
        drop(stop);
        // Its thread may be waiting for a place in the channel.
        drop(incoming);
        let _ = removed.recv_timeout(REMOVE_CAMERA);
    }
    result
}

fn main_loop(
    app: &mut App,
    incoming: &Receiver<Event>,
    previews: &Sender<Request>,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut next_tick = Instant::now() + TICK;
    let mut lookers = 0_usize;
    loop {
        for message in app.take_out() {
            match message {
                Out::Message(message) => write_message(out, &message)?,
                Out::ToPhone { stream, bytes } => write_data(out, stream, &bytes)?,
                Out::Preview(request) => {
                    // Its thread never ends before this one.
                    let _ = previews.send(request);
                }
            }
        }
        let event = incoming.recv_timeout(next_tick.saturating_duration_since(Instant::now()));
        let now = Instant::now();
        match event {
            Ok(Event::Host(Frame::Message(message))) => app.host(message, now),
            Ok(Event::Host(Frame::Data { stream, bytes })) => app.data(stream, bytes, now),
            Ok(Event::Camera(camera)) => app.set_camera(camera),
            Ok(Event::Looks(true)) => {
                lookers += 1;
                app.set_in_use(true, now);
            }
            Ok(Event::Looks(false)) => {
                lookers = lookers.saturating_sub(1);
                if lookers == 0 {
                    app.set_in_use(false, now);
                }
            }
            Ok(Event::Lost) => app.need_key_frame(now),
            Ok(Event::Reply(message)) => write_message(out, &message)?,
            Ok(Event::End) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if now >= next_tick {
            app.tick(now);
            next_tick = now + TICK;
        }
    }
}

/// Making the small pictures must not hold up what comes from DeckStudio.
fn start_preview(screen: Arc<Screen>, events: SyncSender<Event>) -> Sender<Request> {
    let (requests, waiting) = channel::<Request>();
    thread::spawn(move || {
        for request in waiting {
            let (result, error) = match request.answer(&screen) {
                Ok(result) => (result, None),
                Err(e) => (Value::Null, Some(e)),
            };
            let id = request.call;
            let reply = PluginMessage::Reply { id, result, error };
            if events.send(Event::Reply(reply)).is_err() {
                return;
            }
        }
    });
    requests
}

fn prepare(key: &Key) -> Result<Server, String> {
    super::check_windows()?;
    Server::new(key.clone()).map_err(|e| format!("The camera could not be opened: {e}"))
}

/// Dropping the sender removes the camera; the receiver tells when that is done.
fn start_threads(
    server: Server,
    backlog: Arc<Backlog>,
    screen: Arc<Screen>,
    events: &SyncSender<Event>,
    keep_camera: impl FnOnce(&Receiver<()>, &dyn Fn(Result<(), String>)) + Send + 'static,
) -> (Sender<()>, Receiver<()>) {
    let (to, shown) = (events.clone(), screen.clone());
    thread::spawn(move || {
        server.run(&screen, move |looks| {
            let _ = to.send(Event::Looks(looks));
        });
    });
    let to = events.clone();
    thread::spawn(move || {
        decode(&backlog, &shown, || {
            let _ = to.send(Event::Lost);
        });
    });
    let to = events.clone();
    let (stop, stopped) = channel::<()>();
    let (done, removed) = channel();
    thread::spawn(move || {
        keep_camera(&stopped, &|state| {
            let _ = to.send(Event::Camera(state));
        });
        let _ = done.send(());
    });
    (stop, removed)
}

/// Returns, without a camera, when the sender of `stopped` is dropped.
fn keep_camera<C>(
    make: impl Fn() -> Result<C, String>,
    stopped: &Receiver<()>,
    tell: &dyn Fn(Result<(), String>),
) {
    if let Err(e) = super::start_media_foundation() {
        return tell(Err(format!(
            "The media features of Windows do not work: {e}"
        )));
    }
    loop {
        match make() {
            Ok(_camera) => {
                tell(Ok(()));
                let _ = stopped.recv();
                return;
            }
            Err(e) => tell(Err(e)),
        }
        if !matches!(
            stopped.recv_timeout(CAMERA_RETRY),
            Err(RecvTimeoutError::Timeout)
        ) {
            return;
        }
    }
}

fn decode(backlog: &Backlog, screen: &Screen, lost: impl Fn()) {
    if let Err(e) = super::start_media_foundation() {
        eprintln!("no video decoder: {e}");
        return;
    }
    let mut graphics = None;
    let mut decoder: Option<Decoder> = None;
    let mut rotation = 0;
    let mut spare = Vec::new();
    // Since the last picture that worked.
    let mut failures = 0;
    loop {
        let message = match backlog.next() {
            Job::Reset => {
                if failures > 0 {
                    graphics = None;
                }
                (decoder, failures) = (None, 0);
                screen.clear();
                continue;
            }
            Job::Rotation(turn) => {
                rotation = turn;
                // Pictures follow: opening the graphics card takes longer than they may wait.
                if decoder.is_none() {
                    decoder = new_decoder(&mut graphics, failures).ok();
                }
                continue;
            }
            Job::Picture(message) => message,
        };
        let h264 = message.get(PICTURE_HEADER..).unwrap_or_default();
        let ready = match decoder.take() {
            Some(decoder) => Ok(decoder),
            None => new_decoder(&mut graphics, failures),
        };
        let decoded = ready.and_then(|mut ready| {
            let picture = ready.decode(h264, std::mem::take(&mut spare))?;
            // Only one that did not fail is used again.
            decoder = Some(ready);
            Ok(picture)
        });
        match decoded {
            Ok(Some(mut picture)) => {
                failures = 0;
                picture.rotation = rotation;
                let before = screen.show(picture).and_then(Arc::into_inner);
                spare = before.map(|p| p.nv12).unwrap_or_default();
            }
            Ok(None) => {}
            Err(e) => {
                failures += 1;
                if failures <= 3 {
                    eprintln!("a picture of the phone could not be decoded: {e}");
                }
                backlog.restart();
                lost();
            }
        }
    }
}

/// On the graphics card, unless there is none or it has just failed twice.
fn new_decoder(graphics: &mut Option<Graphics>, failures: u32) -> windows::core::Result<Decoder> {
    if failures < 2 {
        if graphics.is_none() {
            *graphics = Graphics::open()
                .inspect_err(|e| eprintln!("decoding without the graphics card: {e}"))
                .ok();
        }
        if graphics.is_some()
            && let Ok(decoder) = Decoder::new(graphics.as_ref())
        {
            return Ok(decoder);
        }
    }
    Decoder::new(None)
}
