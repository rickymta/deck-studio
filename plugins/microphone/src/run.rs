//! Puts the parts together while DeckStudio runs the plugin.

use std::io::{self, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use deckstudio_plugin::{
    Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
};

use crate::app::{App, Out, TICK};
use crate::hurry;
use crate::link;
use crate::playback::Playback;
use crate::player::{self, News, Outputs};
use crate::settings::Settings;

enum Event {
    Host(Frame<HostMessage>),
    /// DeckStudio is gone.
    End,
    Player(News),
    /// Whether SoundStudio takes the phone.
    Linked(bool),
}

/// Runs until the end of `input`. `connect` opens the way to SoundStudio, if that wants the phone.
pub fn serve<W: Write>(
    input: impl Read + Send + 'static,
    mut out: impl Write,
    outputs: impl Outputs + Send + 'static,
    connect: impl FnMut() -> Option<W> + Send + 'static,
) -> Result<(), String> {
    let mut input = BufReader::new(input);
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
        eprintln!("microphone settings could not be read, the defaults are used: {e}");
    }
    // Each has its own: the clocks of the two ends differ.
    let playback = Arc::<Playback>::default();
    let for_link = Arc::<Playback>::default();
    let mut app = App::new(data_dir, settings, playback.clone(), for_link.clone());
    // Short: when this thread is slow, DeckStudio notices it at stdin.
    let (events, incoming) = sync_channel(64);
    let (play, wanted) = channel();
    let sending = Arc::<AtomicBool>::default();
    let (to, from, wanted_now) = (events.clone(), for_link, sending.clone());
    thread::spawn(move || {
        hurry();
        link::run(&from, &wanted_now, connect, |linked| {
            to.send(Event::Linked(linked)).is_ok()
        });
    });
    let to = events.clone();
    thread::spawn(move || {
        player::run(outputs, &playback, &wanted, |news| {
            let _ = to.send(Event::Player(news));
        });
    });
    thread::spawn(move || {
        hurry();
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
    hurry();
    main_loop(&mut app, &incoming, &play, &sending, &mut out).map_err(|e| e.to_string())
}

fn main_loop(
    app: &mut App,
    incoming: &Receiver<Event>,
    play: &Sender<Option<String>>,
    sending: &AtomicBool,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut next_tick = Instant::now() + TICK;
    loop {
        sending.store(app.sending(), Ordering::Relaxed);
        for message in app.take_out() {
            match message {
                Out::Message(message) => write_message(out, &message)?,
                Out::ToPhone { stream, bytes } => write_data(out, stream, &bytes)?,
                Out::Play(id) => play
                    .send(id)
                    .map_err(|_| io::Error::other("the output thread ended"))?,
            }
        }
        let wait = if app.busy() {
            next_tick.saturating_duration_since(Instant::now())
        } else {
            Duration::MAX
        };
        let event = incoming.recv_timeout(wait);
        let now = Instant::now();
        match event {
            Ok(Event::Host(Frame::Message(message))) => app.host(message, now),
            Ok(Event::Host(Frame::Data { stream, bytes })) => app.data(stream, &bytes, now),
            Ok(Event::Player(News::Outputs(outputs))) => app.set_outputs(outputs),
            Ok(Event::Player(News::Problem(problem))) => app.set_problem(problem),
            Ok(Event::Player(News::Playing(id, result))) => app.set_playing(&id, result),
            Ok(Event::Linked(linked)) => app.set_linked(linked),
            Ok(Event::End) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if now >= next_tick {
            app.tick(now);
            next_tick = now + TICK;
        }
    }
}
