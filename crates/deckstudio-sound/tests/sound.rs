use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use deckstudio_sound::{AudioOut, Playing, SoundError, SoundPlayer, SoundStore};

/// Mono 8-bit PCM WAV of `secs` seconds at 8 kHz (silence).
fn wav(secs: u32) -> Vec<u8> {
    let rate = 8000u32;
    let data_len = rate * secs;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes()); // byte rate
    v.extend_from_slice(&1u16.to_le_bytes()); // block align
    v.extend_from_slice(&8u16.to_le_bytes()); // bits
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    v.extend(std::iter::repeat_n(128u8, data_len as usize));
    v
}

#[derive(Default)]
struct FakeOut {
    started: AtomicUsize,
    fail: AtomicBool,
    flags: Mutex<Vec<Arc<FakeState>>>,
}

#[derive(Default)]
struct FakeState {
    stopped: AtomicBool,
    finished: AtomicBool,
}

struct FakePlaying(Arc<FakeState>);

impl Playing for FakePlaying {
    fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
    }
    fn finished(&self) -> bool {
        self.0.stopped.load(Ordering::SeqCst) || self.0.finished.load(Ordering::SeqCst)
    }
}

impl AudioOut for FakeOut {
    fn play(&self, _path: &Path, _volume: f32) -> Result<Box<dyn Playing>, SoundError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(SoundError::Decode("corrupt".into()));
        }
        self.started.fetch_add(1, Ordering::SeqCst);
        let st = Arc::new(FakeState::default());
        self.flags.lock().unwrap().push(st.clone());
        Ok(Box::new(FakePlaying(st)))
    }
}

fn player() -> (Arc<FakeOut>, SoundPlayer) {
    let out = Arc::new(FakeOut::default());
    (out.clone(), SoundPlayer::new(out))
}

#[test]
fn toggle_starts_then_stops() {
    let (out, p) = player();
    let path = PathBuf::from("x.wav");
    p.toggle("a", &path, 80).unwrap();
    assert_eq!(out.started.load(Ordering::SeqCst), 1);
    p.toggle("a", &path, 80).unwrap();
    assert_eq!(out.started.load(Ordering::SeqCst), 1);
    assert!(out.flags.lock().unwrap()[0].stopped.load(Ordering::SeqCst));
}

#[test]
fn finished_sound_restarts_on_next_toggle() {
    let (out, p) = player();
    let path = PathBuf::from("x.wav");
    p.toggle("a", &path, 100).unwrap();
    out.flags.lock().unwrap()[0]
        .finished
        .store(true, Ordering::SeqCst);
    p.toggle("a", &path, 100).unwrap();
    assert_eq!(out.started.load(Ordering::SeqCst), 2);
    assert!(!out.flags.lock().unwrap()[1].stopped.load(Ordering::SeqCst));
}

#[test]
fn two_buttons_play_in_parallel() {
    let (out, p) = player();
    let path = PathBuf::from("x.wav");
    p.toggle("a", &path, 50).unwrap();
    p.toggle("b", &path, 50).unwrap();
    assert_eq!(out.started.load(Ordering::SeqCst), 2);
    let flags = out.flags.lock().unwrap();
    assert!(flags.iter().all(|f| !f.stopped.load(Ordering::SeqCst)));
    drop(flags);
    p.stop_all();
    assert!(
        out.flags
            .lock()
            .unwrap()
            .iter()
            .all(|f| f.stopped.load(Ordering::SeqCst))
    );
}

#[test]
fn corrupt_sound_is_logged_not_panic() {
    let (out, p) = player();
    out.fail.store(true, Ordering::SeqCst);
    let err = p.toggle("a", Path::new("bad.wav"), 100).unwrap_err();
    assert!(matches!(err, SoundError::Decode(_)));
    // A later toggle must try again rather than treat it as playing.
    out.fail.store(false, Ordering::SeqCst);
    p.toggle("a", Path::new("ok.wav"), 100).unwrap();
    assert_eq!(out.started.load(Ordering::SeqCst), 1);
}

#[test]
fn import_stores_by_hash_and_rejects_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let store = SoundStore::open(dir.path().join("sounds")).unwrap();
    let bytes = wav(1);
    let h = store.import(&bytes, "WAV").unwrap();
    assert_eq!(h.len(), 16);
    assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(store.import(&bytes, "wav").unwrap(), h);
    let p = store.path(&h).unwrap();
    assert_eq!(p.extension().unwrap(), "wav");
    assert_eq!(std::fs::read(p).unwrap(), bytes);
    assert!(store.path("../../etc/passwd").is_none());
    assert!(store.path("0000000000000000").is_none());
}

#[test]
fn import_rejects_long_or_large_or_bad_ext() {
    let dir = tempfile::tempdir().unwrap();
    let store = SoundStore::open(dir.path().to_path_buf()).unwrap();
    assert!(matches!(
        store.import(&wav(61), "wav"),
        Err(SoundError::TooLong)
    ));
    assert!(store.import(&wav(60), "wav").is_ok());
    assert!(matches!(
        store.import(&vec![0u8; 10 * 1024 * 1024 + 1], "wav"),
        Err(SoundError::TooLarge)
    ));
    assert!(matches!(
        store.import(&wav(1), "flac"),
        Err(SoundError::BadExtension)
    ));
    assert!(matches!(
        store.import(b"definitely not audio", "mp3"),
        Err(SoundError::Decode(_))
    ));
    assert!(matches!(
        store.import(b"", "wav"),
        Err(SoundError::Decode(_))
    ));
}

#[test]
fn gc_removes_unreferenced_and_stale_tmp_only() {
    let dir = tempfile::tempdir().unwrap();
    let store = SoundStore::open(dir.path().to_path_buf()).unwrap();
    let keep = store.import(&wav(1), "wav").unwrap();
    let drop_h = store.import(&wav(2), "wav").unwrap();
    std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
    std::fs::write(dir.path().join("fresh.wav.1.0.tmp"), b"x").unwrap();
    let set: HashSet<String> = [keep.clone()].into();
    assert_eq!(store.gc(&set).unwrap(), 1);
    assert!(store.path(&keep).is_some());
    assert!(store.path(&drop_h).is_none());
    assert!(dir.path().join("notes.txt").exists());
    assert!(dir.path().join("fresh.wav.1.0.tmp").exists());
}

#[test]
fn rodio_out_garbage_file_is_decode_error_without_device() {
    use deckstudio_sound::RodioOut;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("garbage.wav");
    std::fs::write(&path, b"this is not audio at all").unwrap();
    let out = RodioOut::new();
    assert!(matches!(out.play(&path, 1.0), Err(SoundError::Decode(_))));
    assert!(matches!(
        out.play(&dir.path().join("missing.wav"), 1.0),
        Err(SoundError::Io { .. })
    ));
}

#[test]
#[ignore = "needs an audio output device; plays a short beep"]
fn real_rodio_plays_beep() {
    use deckstudio_sound::RodioOut;
    let dir = tempfile::tempdir().unwrap();
    let store = SoundStore::open(dir.path().to_path_buf()).unwrap();
    // 0.4 s 440 Hz square-ish beep, 8-bit mono 8 kHz.
    let mut b = wav(1);
    for (i, s) in b[44..].iter_mut().enumerate() {
        *s = if i < 3200 && (i / 9) % 2 == 0 {
            170
        } else {
            90
        };
    }
    let h = store.import(&b, "wav").unwrap();
    let path = store.path(&h).unwrap();
    let out = RodioOut::new();
    match out.play(&path, 0.2) {
        Ok(playing) => {
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(!playing.finished());
            playing.stop();
            std::thread::sleep(std::time::Duration::from_millis(150));
            assert!(playing.finished());
        }
        Err(SoundError::NoDevice) => eprintln!("no audio device: skipped"),
        Err(e) => panic!("{e}"),
    }
}
