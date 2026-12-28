//! The whole plugin through its stdin and stdout, with outputs that only pretend.

use std::io::{BufReader, PipeReader, PipeWriter, Read, Write, pipe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use deckstudio_microphone::link::HELLO;
use deckstudio_microphone::outputs::Output;
use deckstudio_microphone::playback::{Feed, Playback};
use deckstudio_microphone::player::{Outputs, Stream};
use deckstudio_microphone::run::serve;
use deckstudio_plugin::{
    Frame, HostMessage, Manifest, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// One device that can be pulled out; it keeps what it plays.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Device>>);

#[derive(Default)]
struct Device {
    there: bool,
    /// Not VB-CABLE itself, which SoundStudio uses.
    own: bool,
    /// Counts up when it is pulled out: what was open then is broken.
    life: u32,
    heard: Vec<f32>,
}

struct Open {
    fake: Fake,
    life: u32,
    closed: Arc<AtomicBool>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

impl Fake {
    fn plug(&self, there: bool) {
        let mut device = self.0.lock().unwrap();
        device.there = there;
        device.life += 1;
        device.heard.clear();
    }

    fn loudest(&self) -> f32 {
        let heard = std::mem::take(&mut self.0.lock().unwrap().heard);
        heard.iter().fold(0.0, |a, b| a.max(b.abs()))
    }
}

impl Outputs for Fake {
    type Stream = Open;

    fn list(&mut self) -> Result<Vec<Output>, String> {
        let device = self.0.lock().unwrap();
        let (there, name) = (
            device.there,
            if device.own {
                "CABLE-A Input (VB-Audio Cable A)"
            } else {
                "CABLE Input (VB-Audio Virtual Cable)"
            },
        );
        let cable = || Output::new("cable".to_owned(), name.to_owned(), "");
        Ok(there.then(cable).into_iter().collect())
    }

    fn open(&mut self, id: &str, playback: Arc<Playback>) -> Result<Open, String> {
        assert_eq!(id, "cable");
        let life = {
            let device = self.0.lock().unwrap();
            if !device.there {
                return Err("Gone.".to_owned());
            }
            device.life
        };
        let fake = self.clone();
        let closed = Arc::<AtomicBool>::default();
        let ended = closed.clone();
        thread::spawn(move || {
            let mut feed = Feed::new(44_100, 2);
            let start = Instant::now();
            for block in 1.. {
                thread::sleep((start + Duration::from_millis(10) * block) - Instant::now());
                let mut sound = [0.0; 882];
                feed.fill(&playback, &mut sound);
                let mut device = fake.0.lock().unwrap();
                if device.life != life || ended.load(Ordering::Relaxed) {
                    return;
                }
                device.heard.extend(sound);
            }
        });
        Ok(Open {
            fake: self.clone(),
            life,
            closed,
        })
    }
}

impl Stream for Open {
    fn failure(&self) -> Option<String> {
        let life = self.fake.0.lock().unwrap().life;
        (life != self.life).then(|| "pulled out".to_owned())
    }
}

struct Host {
    to: PipeWriter,
    from: BufReader<PipeReader>,
    plugin: JoinHandle<Result<(), String>>,
    fake: Fake,
    state: Value,
    _dir: TempDir,
}

fn start() -> Host {
    start_beside(|| None::<PipeWriter>)
}

fn start_beside(connect: impl FnMut() -> Option<PipeWriter> + Send + 'static) -> Host {
    start_with(Fake::default(), connect)
}

fn start_with(fake: Fake, connect: impl FnMut() -> Option<PipeWriter> + Send + 'static) -> Host {
    let dir = tempfile::tempdir().unwrap();
    fake.plug(true);
    let ((input, to), (from, output)) = (pipe().unwrap(), pipe().unwrap());
    let outputs = fake.clone();
    let mut host = Host {
        to,
        from: BufReader::new(from),
        plugin: thread::spawn(move || serve(input, output, outputs, connect)),
        fake,
        state: Value::Null,
        _dir: dir,
    };
    host.send(&HostMessage::Hello {
        protocol: PROTOCOL,
        app_version: "1.0.0".to_owned(),
        data_dir: host._dir.path().to_str().unwrap().to_owned(),
    });
    assert_eq!(host.next(), Frame::Message(PluginMessage::Ready {}));
    host.until(|state| !state["output"].is_null());
    host
}

impl Host {
    fn send(&mut self, message: &HostMessage) {
        write_message(&mut self.to, message).unwrap();
    }

    fn next(&mut self) -> Frame<PluginMessage> {
        let frame = read_frame(&mut self.from).unwrap().expect("a frame");
        if let Frame::Message(PluginMessage::State { state }) = &frame {
            self.state = state.clone();
        }
        frame
    }

    fn until(&mut self, wanted: impl Fn(&Value) -> bool) {
        while !wanted(&self.state) {
            self.next();
        }
    }

    fn open_phone(&mut self) {
        self.send(&HostMessage::Open {
            stream: 1,
            device_id: "a".to_owned(),
            device_name: "Pixel".to_owned(),
        });
        let mut format = vec![0];
        format.extend(
            json!({"type":"format","codec":"pcm16","sampleRate":48000,"channels":1,"frameMs":10})
                .to_string()
                .bytes(),
        );
        write_data(&mut self.to, 1, &format).unwrap();
        loop {
            if let Frame::Data { stream: 1, bytes } = self.next() {
                assert_eq!(
                    bytes,
                    b"\0{\"noiseSuppression\":true,\"type\":\"settings\"}"
                );
                return;
            }
        }
    }

    /// Sends sound as a phone does.
    fn talk(&mut self, time: Duration) {
        let mut frame = vec![1; 9];
        frame.extend([0, 0x40].repeat(480));
        let start = Instant::now();
        for i in 0..(time.as_millis() / 10) as u32 {
            write_data(&mut self.to, 1, &frame).unwrap();
            let next = start + Duration::from_millis(10) * (i + 1);
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }

    fn end(self) {
        let Host {
            to, from, plugin, ..
        } = self;
        drop(to);
        plugin.join().unwrap().unwrap();
        drop(from);
    }
}

#[test]
fn plays_and_survives_a_missing_output() {
    let mut host = start();
    host.open_phone();
    host.until(|state| state["source"]["name"] == "Pixel");
    host.talk(Duration::from_millis(500));
    assert_near(host.fake.loudest(), 0.5);
    host.until(|state| state["level"].as_u64() > Some(80));

    host.fake.plug(false);
    host.talk(Duration::from_millis(2500));
    host.until(|state| state["output"].is_null());
    host.fake.plug(true);
    host.talk(Duration::from_millis(2500));
    host.until(|state| !state["output"].is_null() && state["error"].is_null());
    assert_near(host.fake.loudest(), 0.5);

    // Garbage of the phone does no harm.
    for garbage in [&[][..], &[0, 1, 2], &[1; 8], &[9; 100_000]] {
        write_data(&mut host.to, 1, garbage).unwrap();
        write_data(&mut host.to, 7, garbage).unwrap();
    }
    let (id, method) = (5, "settings".to_owned());
    let params = json!({"output":null,"gain":50,"muted":false,"noiseSuppression":true});
    host.send(&HostMessage::Call { id, method, params });
    loop {
        if let Frame::Message(PluginMessage::Reply { id, error, .. }) = host.next() {
            assert_eq!((id, error), (5, None));
            break;
        }
    }
    host.talk(Duration::from_millis(300));
    host.fake.loudest();
    host.talk(Duration::from_millis(200));
    assert_near(host.fake.loudest(), 0.25);
    host.end();
}

#[test]
fn soundstudio_gets_the_phone_instead_of_the_cable() {
    let (mut from, to) = pipe().unwrap();
    let mut way = Some(to);
    let mut host = start_beside(move || way.take());
    // Nothing is sent before a phone is there.
    host.open_phone();
    let heard = thread::spawn(move || {
        let mut heard = vec![0; HELLO.len() + 2 * 48_000];
        from.read_exact(&mut heard).unwrap();
        // Dropping `from` is SoundStudio closing its end.
        heard
    });
    host.talk(Duration::from_millis(700));
    host.until(|state| state["soundStudio"] == true);
    host.fake.loudest();
    host.talk(Duration::from_millis(300));
    assert_eq!(host.fake.loudest(), 0.0);
    // It goes back to the cable by itself.
    host.talk(Duration::from_millis(1000));
    host.until(|state| state["soundStudio"] == false);
    host.fake.loudest();
    host.talk(Duration::from_millis(800));
    assert_near(host.fake.loudest(), 0.5);

    let heard = heard.join().unwrap();
    assert_eq!(heard[..HELLO.len()], HELLO);
    let samples: Vec<_> = heard[HELLO.len()..]
        .chunks(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0)
        .collect();
    let full = samples.iter().filter(|x| (**x - 0.5).abs() < 0.01).count();
    assert!(full > 40_000, "only {full} of 48000 samples arrived");
    host.end();
}

#[test]
fn soundstudio_and_a_cable_of_its_own_both_get_the_phone() {
    let (mut from, to) = pipe().unwrap();
    let mut way = Some(to);
    let fake = Fake::default();
    fake.0.lock().unwrap().own = true;
    let mut host = start_with(fake, move || way.take());
    host.open_phone();
    let heard = thread::spawn(move || {
        let mut heard = vec![0; HELLO.len() + 2 * 48_000];
        from.read_exact(&mut heard).unwrap();
        heard
    });
    host.talk(Duration::from_millis(700));
    host.until(|state| state["soundStudio"] == true);
    host.fake.loudest();
    host.talk(Duration::from_millis(500));
    // All of it, not every other piece.
    let cable = std::mem::take(&mut host.fake.0.lock().unwrap().heard);
    let full = cable.iter().filter(|x| (**x - 0.5).abs() < 0.01).count();
    assert!(full * 10 > cable.len() * 8, "{full} of {}", cable.len());
    assert_eq!(host.state["output"]["id"], "cable");
    host.talk(Duration::from_millis(500));

    let heard = heard.join().unwrap();
    let samples = heard[HELLO.len()..].chunks(2);
    let full = samples
        .filter(|b| (f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0 - 0.5).abs() < 0.01)
        .count();
    assert!(full > 40_000, "only {full} of 48000 samples arrived");
    host.end();
}

#[test]
fn ends_when_it_is_told_to() {
    let mut host = start();
    host.send(&HostMessage::Shutdown {});
    host.plugin.join().unwrap().unwrap();
}

#[test]
fn a_broken_host_ends_it() {
    let mut host = start();
    host.to.write_all(&[0xff; 100]).unwrap();
    host.plugin.join().unwrap().unwrap();

    let (input, mut to) = pipe().unwrap();
    write_message(&mut to, &HostMessage::Shutdown {}).unwrap();
    assert!(serve(input, Vec::new(), Fake::default(), || None::<PipeWriter>).is_err());
}

#[test]
fn the_manifest_fits() {
    let manifest: Manifest = serde_json::from_str(include_str!("../plugin.json")).unwrap();
    assert_eq!(manifest.id, "microphone");
    assert_eq!(manifest.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest.protocol, PROTOCOL);
    assert_eq!(manifest.program, "deckstudio-microphone.exe");
    assert!(!manifest.setup);
}

#[track_caller]
fn assert_near(got: f32, expected: f32) {
    assert!((got - expected).abs() < 0.01, "{got}, not {expected}");
}
