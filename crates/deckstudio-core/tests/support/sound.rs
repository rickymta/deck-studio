//! A sound source the test plays by hand.
#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use deckstudio_audio::{AudioError, LoopbackSource};
use deckstudio_core::speaker::FRAME_SAMPLES;

pub struct FakeSource {
    supported: bool,
    tx: Sender<Result<Vec<i16>, AudioError>>,
    rx: Mutex<Receiver<Result<Vec<i16>, AudioError>>>,
    pub starts: AtomicUsize,
    pub running: AtomicBool,
}

impl FakeSource {
    pub fn new() -> Arc<Self> {
        Self::with(true)
    }

    pub fn unsupported() -> Arc<Self> {
        Self::with(false)
    }

    fn with(supported: bool) -> Arc<Self> {
        let (tx, rx) = channel();
        Arc::new(Self {
            supported,
            tx,
            rx: Mutex::new(rx),
            starts: AtomicUsize::new(0),
            running: AtomicBool::new(false),
        })
    }

    pub fn play(&self, pcm: Vec<i16>) {
        self.tx.send(Ok(pcm)).unwrap();
    }

    /// One whole frame holding only `value`.
    pub fn play_frame(&self, value: i16) {
        self.play(vec![value; FRAME_SAMPLES]);
    }

    pub fn fail(&self, e: AudioError) {
        self.tx.send(Err(e)).unwrap();
    }

    /// Waits until the capture runs (or does not).
    pub async fn wait_running(&self, want: bool) {
        for _ in 0..200 {
            if self.running.load(Ordering::SeqCst) == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("capture running is not {want}");
    }
}

impl LoopbackSource for FakeSource {
    fn supported(&self) -> bool {
        self.supported
    }

    fn run(&self, stop: &AtomicBool, sink: &mut dyn FnMut(&[i16])) -> Result<(), AudioError> {
        let rx = self.rx.lock().unwrap();
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        let result = loop {
            if stop.load(Ordering::Relaxed) {
                break Ok(());
            }
            match rx.recv_timeout(Duration::from_millis(5)) {
                Ok(Ok(pcm)) => sink(&pcm),
                Ok(Err(e)) => break Err(e),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break Ok(()),
            }
        };
        self.running.store(false, Ordering::SeqCst);
        result
    }
}
