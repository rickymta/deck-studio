//! The whole way of a picture, except the service of Windows in the middle: H.264 over the real
//! protocol into the plugin, its pipe, the media source, and a reader as programs use it.
#![cfg(windows)]
#![allow(unsafe_code)]

mod support;

use std::io::{PipeWriter, pipe};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use deckstudio_plugin::{
    Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
};
use deckstudio_webcam::win::{check_windows, run::serve};
use deckstudio_webcam_source::com::{CLASS, DllGetClassObject};
use deckstudio_webcam_source::link::{KEY_ATTRIBUTE, Key};
use deckstudio_webcam_source::waiting;
use serde_json::{Value, json};
use support::{Encoder, format, number, picture};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::IClassFactory;
use windows::core::{GUID, HSTRING, Interface};

const FPS: u32 = 30;
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / FPS as u64);

/// The plugin, as DeckStudio sees it.
struct Host {
    to: PipeWriter,
    from: Receiver<Frame<PluginMessage>>,
    state: Value,
    key_frames_asked: usize,
    _dir: tempfile::TempDir,
}

impl Host {
    fn start(key: Key) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (input, mut to) = pipe().unwrap();
        let (mut out, output) = pipe().unwrap();
        thread::spawn(move || serve(input, output, key, |_| Ok(())));
        let (send, from) = channel();
        thread::spawn(move || {
            while let Ok(Some(frame)) = read_frame(&mut out) {
                let _ = send.send(frame);
            }
        });
        let hello = HostMessage::Hello {
            protocol: PROTOCOL,
            app_version: "0".to_owned(),
            data_dir: dir.path().to_str().unwrap().to_owned(),
        };
        write_message(&mut to, &hello).unwrap();
        let ready = from.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(ready, Frame::Message(PluginMessage::Ready {}));
        Self {
            to,
            from,
            state: Value::Null,
            key_frames_asked: 0,
            _dir: dir,
        }
    }

    fn send(&mut self, message: &HostMessage) {
        write_message(&mut self.to, message).unwrap();
    }

    fn phone(&mut self, stream: u32, bytes: &[u8]) {
        write_data(&mut self.to, stream, bytes).unwrap();
        self.receive();
    }

    fn open(&mut self, stream: u32) {
        self.send(&HostMessage::Open {
            stream,
            device_id: "d".to_owned(),
            device_name: "Test phone".to_owned(),
        });
    }

    fn receive(&mut self) {
        while let Ok(frame) = self.from.try_recv() {
            match frame {
                Frame::Message(PluginMessage::State { state }) => self.state = state,
                Frame::Data { bytes, .. } if bytes.ends_with(br#"{"type":"keyframe"}"#) => {
                    self.key_frames_asked += 1;
                }
                _ => {}
            }
        }
    }
}

/// A program that uses the camera, as far as Windows would let it see our source.
struct Program {
    reader: IMFSourceReader,
    width: usize,
    height: usize,
}

impl Program {
    fn open(key: &Key, width: usize, height: usize) -> Self {
        support::Encoder::new(640, 480, FPS, 1_000_000); // Starts Media Foundation here.
        let first = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        unsafe {
            let mut factory = std::ptr::null_mut();
            DllGetClassObject(&CLASS, &IClassFactory::IID, &mut factory).unwrap();
            let factory = IClassFactory::from_raw(factory);
            let activate: IMFActivate = factory.CreateInstance(None).unwrap();
            let name = GUID::from_u128(KEY_ATTRIBUTE);
            activate
                .SetString(&name, &HSTRING::from(key.as_str()))
                .unwrap();
            let source: IMFMediaSource = activate.ActivateObject().unwrap();
            let reader = MFCreateSourceReaderFromMediaSource(&source, None).unwrap();
            let size = ((width as u64) << 32) | height as u64;
            let format = (0..)
                .map(|at| reader.GetNativeMediaType(first, at).unwrap())
                .find(|f| f.GetUINT64(&MF_MT_FRAME_SIZE).unwrap() == size)
                .unwrap();
            reader.SetCurrentMediaType(first, None, &format).unwrap();
            Self {
                reader,
                width,
                height,
            }
        }
    }

    fn read(&self) -> Vec<u8> {
        let first = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        loop {
            let (mut sample, mut flags) = (None, 0);
            unsafe {
                self.reader
                    .ReadSample(first, 0, None, Some(&mut flags), None, Some(&mut sample))
                    .unwrap();
                if let Some(sample) = sample {
                    let rows: IMF2DBuffer = sample.GetBufferByIndex(0).unwrap().cast().unwrap();
                    let mut nv12 = vec![0; rows.GetContiguousLength().unwrap() as usize];
                    rows.ContiguousCopyTo(&mut nv12).unwrap();
                    return nv12;
                }
            }
        }
    }

    fn is_waiting(&self, nv12: &[u8]) -> bool {
        nv12 == waiting::picture(self.width as u32, self.height as u32)
    }

    /// Reads until `good`. The limit is long: a build machine may be busy with other things.
    fn wait_for(&self, good: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            let nv12 = self.read();
            if good(&nv12) {
                return Some(nv12);
            }
        }
        None
    }
}

#[test]
fn pictures_arrive_in_time_and_the_waiting_picture_comes_back() {
    if let Err(e) = check_windows() {
        eprintln!("skipped: {e}");
        return;
    }
    const SIZE: (usize, usize) = (1280, 720);
    let key = Key::from_bytes([0x5a; 32]);
    let mut host = Host::start(key.clone());
    let started = Instant::now();
    let (seen, results) = channel();
    let program_key = key.clone();
    let program = thread::spawn(move || {
        let program = Program::open(&program_key, SIZE.0, SIZE.1);
        assert!(program.is_waiting(&program.read()));
        let live = |nv12: &[u8]| !program.is_waiting(nv12);
        program.wait_for(live).expect("the pictures of the phone");
        for _ in 0..90 {
            let nv12 = program.read();
            let at = started.elapsed().as_millis() as u32;
            let _ = seen.send((at, number(&nv12, SIZE.0, SIZE.1), nv12));
        }
        drop(seen);
        // The phone leaves.
        assert!(program.wait_for(|nv12| program.is_waiting(nv12)).is_some());
        // It is back, on its side: upright in the middle. The numbers are now at the right edge.
        let turned = program.wait_for(|nv12| !program.is_waiting(nv12)).unwrap();
        assert_eq!(turned[360 * 1280 + 10], 16);
        assert!(turned[360 * 1280 + 640] > 40);
    });

    host.open(1);
    host.phone(1, &format(SIZE.0 as u32, SIZE.1 as u32, FPS, 0));
    let mut encoder = Encoder::new(SIZE.0 as u32, SIZE.1 as u32, FPS, 4_000_000);
    let mut next = Instant::now();
    let mut pace = || {
        next += FRAME;
        thread::sleep(next.saturating_duration_since(Instant::now()));
    };
    let mut samples = Vec::new();
    let mut answered = 0;
    let mut sent = 0;
    loop {
        // The number is the time at which the camera of the phone took the picture.
        let taken = started.elapsed().as_millis() as u32;
        if host.key_frames_asked > answered {
            answered = host.key_frames_asked;
            encoder.force_key_frame();
        }
        let message = encoder.message(&picture(SIZE.0, SIZE.1, taken));
        host.phone(1, &message);
        sent += 1;
        pace();
        match results.try_recv() {
            Ok(sample) => samples.push(sample),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            Err(_) => {}
        }
        assert!(started.elapsed() < Duration::from_secs(60), "stuck");
    }
    assert!(host.key_frames_asked > 0);
    assert_eq!(host.state["inUse"], true);
    assert_eq!(host.state["source"]["width"], 1280);
    let fps = host.state["source"]["fps"].as_u64().unwrap();
    // A busy computer sends fewer than it should.
    let real = sent * 1000 / started.elapsed().as_millis() as u64;
    assert!((real / 2..=35).contains(&fps), "{fps}, sent {real}");

    samples.extend(results.try_iter());
    let mut delays: Vec<u32> = samples
        .iter()
        .map(|(at, taken, _)| at - taken.expect("a whole picture"))
        .collect();
    let mut different: Vec<_> = samples.iter().map(|(_, taken, _)| taken).collect();
    assert!(different.is_sorted(), "a picture came after a newer one");
    different.dedup();
    delays.sort_unstable();
    let (middle, worst) = (delays[delays.len() / 2], delays[delays.len() - 1]);
    eprintln!(
        "delay from encoder to program: {middle} ms, at most {worst} ms; {} pictures of {}",
        different.len(),
        samples.len()
    );
    assert!(middle < 150, "{middle} ms");
    // The right way round.
    let (_, _, nv12) = &samples[0];
    assert!(nv12[200 * 1280 + 100] > 180 && nv12[200 * 1280 + 1200] < 80);

    host.send(&HostMessage::Close { stream: 1 });
    thread::sleep(Duration::from_millis(500));
    host.open(2);
    host.phone(2, &format(SIZE.0 as u32, SIZE.1 as u32, FPS, 90));
    let mut encoder = Encoder::new(SIZE.0 as u32, SIZE.1 as u32, FPS, 4_000_000);
    while !program.is_finished() {
        let message = encoder.message(&picture(SIZE.0, SIZE.1, 0));
        host.phone(2, &message);
        pace();
    }
    program.join().unwrap();
}

/// No program has the camera open here.
#[test]
fn the_preview_shows_the_phone_by_itself() {
    if let Err(e) = check_windows() {
        eprintln!("skipped: {e}");
        return;
    }
    let mut host = Host::start(Key::from_bytes([0x77; 32]));
    host.open(1);
    host.phone(1, &format(1280, 720, FPS, 0));
    let mut encoder = Encoder::new(1280, 720, FPS, 4_000_000);
    let ask = |host: &mut Host, seen: Value| {
        host.send(&HostMessage::Call {
            id: 3,
            method: "preview".to_owned(),
            params: json!({ "seen": seen }),
        });
    };
    ask(&mut host, Value::Null);
    let end = Instant::now() + Duration::from_secs(20);
    let image = loop {
        assert!(Instant::now() < end, "no picture");
        write_data(&mut host.to, 1, &encoder.message(&picture(1280, 720, 9))).unwrap();
        thread::sleep(FRAME);
        let mut answer = None;
        while let Ok(frame) = host.from.try_recv() {
            match frame {
                Frame::Message(PluginMessage::Reply { result, error, .. }) => {
                    assert_eq!(error, None);
                    answer = Some(result);
                }
                Frame::Message(PluginMessage::State { state }) => host.state = state,
                Frame::Data { bytes, .. } if bytes.ends_with(br#"{"type":"keyframe"}"#) => {
                    encoder.force_key_frame();
                }
                _ => {}
            }
        }
        if let Some(answer) = answer {
            if let Some(image) = answer["image"].as_str() {
                break image.to_owned();
            }
            ask(&mut host, answer["number"].clone());
        }
    };
    // A JPEG file, in Base64.
    assert!(image.starts_with("/9j/") && image.len() > 2000);
    assert_eq!(host.state["inUse"], false);
}

#[test]
fn survives_garbage_and_a_phone_that_is_too_fast() {
    if let Err(e) = check_windows() {
        eprintln!("skipped: {e}");
        return;
    }
    let key = Key::from_bytes([0xa5; 32]);
    let mut host = Host::start(key.clone());
    let program_key = key.clone();
    let program = thread::spawn(move || {
        let program = Program::open(&program_key, 640, 480);
        program.wait_for(|nv12| number(nv12, 640, 480) == Some(77))
    });
    host.open(1);
    host.phone(1, &format(640, 480, FPS, 0));
    let end = Instant::now() + Duration::from_secs(2);
    let mut random = 1_u32;
    while Instant::now() < end {
        let mut noise = vec![1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0x67];
        for _ in 0..2000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            noise.push((random >> 24) as u8);
        }
        host.phone(1, &noise);
        thread::sleep(Duration::from_millis(5));
    }
    // A thousand pictures at once, broken ones among them, then a good stream.
    let mut encoder = Encoder::new(640, 480, FPS, 1_000_000);
    let good = encoder.message(&picture(640, 480, 5));
    for at in 0..1000 {
        let end = if at % 3 == 0 {
            good.len() / 2
        } else {
            good.len()
        };
        host.phone(1, &good[..end]);
    }
    while !program.is_finished() {
        let message = encoder.message(&picture(640, 480, 77));
        host.phone(1, &message);
        thread::sleep(FRAME);
    }
    assert!(program.join().unwrap().is_some());
    // Still answers.
    host.send(&HostMessage::Call {
        id: 9,
        method: "stop".to_owned(),
        params: json!({}),
    });
    thread::sleep(Duration::from_secs(1));
    host.receive();
    assert_eq!(host.state["source"], Value::Null);
}

#[test]
fn a_program_without_the_key_sees_nothing() {
    if check_windows().is_err() {
        return;
    }
    let key = Key::from_bytes([0x11; 32]);
    let _host = Host::start(key.clone());
    let mut wrong = key.secret().map(|_| b'0');
    wrong[0] = b'1';
    // It is made right after the plugin said that it is ready.
    let mut pipe = loop {
        let mut options = std::fs::OpenOptions::new();
        match options.read(true).write(true).open(key.pipe_name()) {
            Ok(pipe) => break pipe,
            Err(_) => thread::sleep(Duration::from_millis(5)),
        }
    };
    use std::io::{Read, Write};
    pipe.write_all(&wrong).unwrap();
    let _ = pipe.write_all(&[0; 8]);
    assert!(matches!(pipe.read(&mut [0; 1]), Ok(0) | Err(_)));
}

/// Only what ends before the camera is made: an installed driver would show it to the whole system.
#[test]
fn the_program_ends_with_its_input() {
    let run = |input: &[u8]| {
        let mut plugin = Command::new(env!("CARGO_BIN_EXE_deckstudio-webcam"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        plugin.stdin.take().unwrap().write_all(input).unwrap();
        plugin.wait_with_output().unwrap()
    };
    let output = run(&[]);
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    let output = run(&[0xff; 64]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn the_manifest_belongs_to_this_version() {
    let manifest: deckstudio_plugin::Manifest =
        serde_json::from_str(include_str!("../plugin.json")).unwrap();
    assert_eq!(manifest.id, "webcam");
    assert_eq!(manifest.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest.protocol, PROTOCOL);
    assert_eq!(manifest.program, "deckstudio-webcam.exe");
    assert!(manifest.setup);
}
