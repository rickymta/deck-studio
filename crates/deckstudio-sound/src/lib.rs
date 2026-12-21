//! Sound store (`sounds/<hash>.<ext>`) and per-button sound player.
//!
//! Playback goes through the [`AudioOut`] trait so the player logic is
//! testable without an audio device; [`RodioOut`] is the real backend.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rodio::{Decoder, Source};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub const MAX_SOUND_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_SOUND_SECS: u64 = 60;
/// How long the output device stays open after the last sound ended, so the
/// tail in the OS buffer is not clipped and rapid re-triggers reuse it.
const DEVICE_IDLE_GRACE: Duration = Duration::from_secs(2);
const EXTENSIONS: [&str; 3] = ["wav", "mp3", "ogg"];

/// Temp files older than this are leftovers of a crashed write.
const STALE_TMP_AGE: Duration = Duration::from_secs(3600);

#[derive(Debug, Error)]
pub enum SoundError {
    #[error("sound file is larger than 10 MB")]
    TooLarge,
    #[error("unsupported sound format (use WAV, MP3 or OGG)")]
    BadExtension,
    #[error("sound is longer than 60 seconds")]
    TooLong,
    #[error("cannot decode sound: {0}")]
    Decode(String),
    #[error("no audio output device available")]
    NoDevice,
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

// ---------------------------------------------------------------- store

pub struct SoundStore {
    dir: PathBuf,
}

impl SoundStore {
    /// Creates `dir` if needed.
    pub fn open(dir: PathBuf) -> Result<Self, SoundError> {
        std::fs::create_dir_all(&dir).map_err(|source| SoundError::Io {
            path: dir.clone(),
            source,
        })?;
        Ok(Self { dir })
    }

    /// Validates (size, extension, decodability, length ≤ 60 s) and stores
    /// the original bytes as `<hash>.<ext>`. Returns the hash (16 hex chars
    /// of SHA-256 over the file bytes).
    pub fn import(&self, bytes: &[u8], ext: &str) -> Result<String, SoundError> {
        if bytes.len() > MAX_SOUND_BYTES {
            return Err(SoundError::TooLarge);
        }
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        if !EXTENSIONS.contains(&ext.as_str()) {
            return Err(SoundError::BadExtension);
        }
        check_duration(bytes)?;
        let digest = Sha256::digest(bytes);
        let hash: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        // Same bytes under another extension would be a different file; keep
        // whichever is already there.
        if self.path(&hash).is_none() {
            write_atomic(&self.dir.join(format!("{hash}.{ext}")), bytes)?;
        }
        Ok(hash)
    }

    /// Path of the stored file for `hash`, if it exists. Anything that is not
    /// exactly 16 lowercase hex characters yields `None`.
    pub fn path(&self, hash: &str) -> Option<PathBuf> {
        if !is_hash(hash) {
            return None;
        }
        EXTENSIONS
            .iter()
            .map(|e| self.dir.join(format!("{hash}.{e}")))
            .find(|p| p.is_file())
    }

    /// Deletes stored sounds whose hash is not in `keep`, and temp files older
    /// than one hour. Returns the number of sounds removed.
    pub fn gc(&self, keep: &HashSet<String>) -> Result<usize, SoundError> {
        let io = |source| SoundError::Io {
            path: self.dir.clone(),
            source,
        };
        let mut removed = 0;
        for entry in std::fs::read_dir(&self.dir).map_err(io)? {
            let path = entry.map_err(io)?.path();
            let ext = path.extension().and_then(|e| e.to_str());
            if ext == Some("tmp") {
                let stale = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| std::time::SystemTime::now().duration_since(m).ok())
                    .is_some_and(|age| age >= STALE_TMP_AGE);
                if stale {
                    let _ = std::fs::remove_file(&path);
                }
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str());
            let Some(stem) =
                stem.filter(|s| is_hash(s) && ext.is_some_and(|e| EXTENSIONS.contains(&e)))
            else {
                continue;
            };
            if !keep.contains(stem) {
                std::fs::remove_file(&path).map_err(|source| SoundError::Io {
                    path: path.clone(),
                    source,
                })?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

fn is_hash(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn check_duration(bytes: &[u8]) -> Result<(), SoundError> {
    let limit = Duration::from_secs(MAX_SOUND_SECS);
    let decoder = Decoder::builder()
        .with_data(Cursor::new(bytes.to_vec()))
        .with_byte_len(bytes.len() as u64)
        .build()
        .map_err(|e| SoundError::Decode(e.to_string()))?;
    if let Some(total) = decoder.total_duration() {
        return if total > limit {
            Err(SoundError::TooLong)
        } else {
            Ok(())
        };
    }
    // Unknown length: count samples, giving up one sample past the limit.
    let per_sec = u64::from(decoder.sample_rate().get()) * u64::from(decoder.channels().get());
    let max_samples = per_sec * MAX_SOUND_SECS;
    if decoder.take(max_samples as usize + 1).count() as u64 > max_samples {
        return Err(SoundError::TooLong);
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SoundError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{}.{n}.tmp", std::process::id()));
    let tmp = path.with_file_name(tmp_name);
    let result = (|| {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|source| SoundError::Io {
        path: path.to_path_buf(),
        source,
    })
}

// --------------------------------------------------------------- player

pub trait AudioOut: Send + Sync {
    /// Starts playing `path` at `volume` (0.0–1.0).
    fn play(&self, path: &Path, volume: f32) -> Result<Box<dyn Playing>, SoundError>;
}

pub trait Playing: Send {
    fn stop(&self);
    fn finished(&self) -> bool;
}

/// One playback channel per button id: toggling a playing button stops it,
/// toggling an idle (or finished) one starts it. Buttons play in parallel.
pub struct SoundPlayer {
    out: Arc<dyn AudioOut>,
    channels: Mutex<HashMap<String, Box<dyn Playing>>>,
}

impl SoundPlayer {
    pub fn new(out: Arc<dyn AudioOut>) -> Self {
        Self {
            out,
            channels: Mutex::new(HashMap::new()),
        }
    }

    /// `volume` is 0–100 (values above are clamped).
    ///
    /// Blocking: starting a sound is a round trip to the audio thread (it may
    /// open the output device, up to 10 s). Callers on tokio must use
    /// `spawn_blocking`. The internal lock is not held during that round trip;
    /// if two toggles for the same button race, the first started sound is
    /// kept and the later one is stopped immediately.
    pub fn toggle(&self, button_id: &str, path: &Path, volume: u8) -> Result<(), SoundError> {
        {
            let mut channels = self.channels.lock().unwrap_or_else(|e| e.into_inner());
            channels.retain(|_, p| !p.finished());
            if let Some(playing) = channels.remove(button_id) {
                playing.stop();
                return Ok(());
            }
        }
        let vol = f32::from(volume.min(100)) / 100.0;
        let playing = self.out.play(path, vol)?;
        let mut channels = self.channels.lock().unwrap_or_else(|e| e.into_inner());
        match channels.get(button_id) {
            Some(existing) if !existing.finished() => playing.stop(),
            _ => {
                channels.insert(button_id.to_string(), playing);
            }
        }
        Ok(())
    }

    pub fn stop_all(&self) {
        let mut channels = self.channels.lock().unwrap_or_else(|e| e.into_inner());
        for (_, p) in channels.drain() {
            p.stop();
        }
    }
}

// ---------------------------------------------------------------- rodio

enum Cmd {
    Play {
        id: u64,
        path: PathBuf,
        volume: f32,
        finished: Arc<AtomicBool>,
        reply: Sender<Result<(), SoundError>>,
    },
    Stop(u64),
}

/// rodio backend. The output stream lives on a dedicated thread (it is
/// `!Send` on some platforms); `play`/`stop` are commands over a channel.
/// The device is opened on first use, so a machine without audio only fails
/// at play time with [`SoundError::NoDevice`].
pub struct RodioOut {
    tx: Sender<Cmd>,
    next_id: AtomicU64,
}

impl RodioOut {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new()
            .name("deckstudio-audio".into())
            .spawn(move || audio_thread(rx))
        {
            tracing::error!("cannot spawn audio thread: {e}");
        }
        Self {
            tx,
            next_id: AtomicU64::new(1),
        }
    }
}

impl Default for RodioOut {
    fn default() -> Self {
        Self::new()
    }
}

struct RodioPlaying {
    id: u64,
    tx: Sender<Cmd>,
    finished: Arc<AtomicBool>,
}

impl Playing for RodioPlaying {
    fn stop(&self) {
        self.finished.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Cmd::Stop(self.id));
    }
    fn finished(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }
}

impl AudioOut for RodioOut {
    fn play(&self, path: &Path, volume: f32) -> Result<Box<dyn Playing>, SoundError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let finished = Arc::new(AtomicBool::new(false));
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(Cmd::Play {
                id,
                path: path.to_path_buf(),
                volume,
                finished: finished.clone(),
                reply,
            })
            .map_err(|_| SoundError::NoDevice)?;
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(result) => result?,
            Err(_) => {
                // Queued behind the Play: stops it if it starts late.
                let _ = self.tx.send(Cmd::Stop(id));
                return Err(SoundError::NoDevice);
            }
        }
        Ok(Box::new(RodioPlaying {
            id,
            tx: self.tx.clone(),
            finished,
        }))
    }
}

fn audio_thread(rx: Receiver<Cmd>) {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut sink: Option<rodio::MixerDeviceSink> = None;
    let mut active: HashMap<u64, (rodio::Player, Arc<AtomicBool>)> = HashMap::new();
    let mut empty_since: Option<Instant> = None;
    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(cmd) => Some(cmd),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => {
                tracing::debug!("audio thread: command channel closed, exiting");
                break;
            }
        };
        let step = catch_unwind(AssertUnwindSafe(|| {
            if let Some(cmd) = cmd {
                if matches!(cmd, Cmd::Play { .. }) {
                    empty_since = None;
                }
                handle(cmd, &mut sink, &mut active);
            }
            active.retain(|_, (player, flag)| {
                let done = player.empty();
                if done {
                    flag.store(true, Ordering::SeqCst);
                }
                !done
            });
            // Release the device after a quiet spell so the next play reopens
            // the current default output (e.g. after a Windows device switch).
            if active.is_empty() {
                let since = *empty_since.get_or_insert_with(Instant::now);
                if should_release(Some(since), Instant::now()) {
                    sink = None;
                }
            } else {
                empty_since = None;
            }
        }));
        if let Err(payload) = step {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".into());
            tracing::error!("audio thread: panic while handling a command: {msg}; continuing");
            for (_, (player, flag)) in active.drain() {
                player.stop();
                flag.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// True once the player set has been empty for at least [`DEVICE_IDLE_GRACE`].
fn should_release(empty_since: Option<Instant>, now: Instant) -> bool {
    empty_since.is_some_and(|t| now.saturating_duration_since(t) >= DEVICE_IDLE_GRACE)
}

fn handle(
    cmd: Cmd,
    sink: &mut Option<rodio::MixerDeviceSink>,
    active: &mut HashMap<u64, (rodio::Player, Arc<AtomicBool>)>,
) {
    match cmd {
        Cmd::Play {
            id,
            path,
            volume,
            finished,
            reply,
        } => match start(sink, &path, volume) {
            Ok(player) => {
                if reply.send(Ok(())).is_ok() {
                    active.insert(id, (player, finished));
                } else {
                    // The caller timed out and gave up: nobody holds a handle.
                    player.stop();
                }
            }
            Err(e) => {
                let _ = reply.send(Err(e));
            }
        },
        Cmd::Stop(id) => {
            if let Some((player, flag)) = active.remove(&id) {
                player.stop();
                flag.store(true, Ordering::SeqCst);
            }
        }
    }
}

fn start(
    sink: &mut Option<rodio::MixerDeviceSink>,
    path: &Path,
    volume: f32,
) -> Result<rodio::Player, SoundError> {
    let file = std::fs::File::open(path).map_err(|source| SoundError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let source = Decoder::try_from(file).map_err(|e| SoundError::Decode(e.to_string()))?;
    if sink.is_none() {
        let mut s = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| {
            tracing::warn!("cannot open audio output: {e}");
            SoundError::NoDevice
        })?;
        s.log_on_drop(false);
        *sink = Some(s);
    }
    let Some(sink) = sink.as_ref() else {
        return Err(SoundError::NoDevice);
    };
    let player = rodio::Player::connect_new(sink.mixer());
    player.set_volume(volume);
    player.append(source);
    Ok(player)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_only_after_grace() {
        let t0 = Instant::now();
        assert!(!should_release(None, t0));
        assert!(!should_release(Some(t0), t0));
        assert!(!should_release(
            Some(t0),
            t0 + DEVICE_IDLE_GRACE - Duration::from_millis(1)
        ));
        assert!(should_release(Some(t0), t0 + DEVICE_IDLE_GRACE));
    }
}
