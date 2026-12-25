//! System volume, speaker mute and microphone mute.
//!
//! Callers use the [`AudioControl`] trait; [`SystemAudio`] is the real
//! backend (Windows Core Audio, macOS `osascript`, unsupported elsewhere) and
//! [`FakeAudio`] is an in-memory stand-in for tests of other crates.

use std::collections::HashMap;
use std::sync::Mutex;

use thiserror::Error;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod win_core_audio;
#[cfg(windows)]
mod win_loopback;

mod loopback;

pub use loopback::{CHANNELS, LoopbackSource, SAMPLE_RATE, SystemLoopback};

#[cfg(target_os = "macos")]
use macos as backend;
#[cfg(windows)]
use win_core_audio as backend;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AudioError {
    #[error("system audio is not supported on this platform")]
    Unsupported,
    #[error("no audio device available")]
    NoDevice,
    #[error("audio backend error: {0}")]
    Backend(String),
}

/// One poll of the system audio. Speakers (volume and mute together) and the
/// microphone succeed or fail independently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioReadout {
    /// `(volume 0..=100, muted)`.
    pub speakers: Result<(u8, bool), AudioError>,
    pub mic_muted: Result<bool, AudioError>,
}

/// Volume is 0..=100. Every call is synchronous and may block briefly, so
/// async callers use `spawn_blocking`. Implementations never panic.
pub trait AudioControl: Send + Sync {
    fn volume(&self) -> Result<u8, AudioError>;
    fn set_volume(&self, v: u8) -> Result<(), AudioError>;
    fn muted(&self) -> Result<bool, AudioError>;
    fn set_muted(&self, m: bool) -> Result<(), AudioError>;
    fn mic_muted(&self) -> Result<bool, AudioError>;
    fn set_mic_muted(&self, m: bool) -> Result<(), AudioError>;

    /// Reads everything at once. The default calls the single reads; a backend
    /// where each read is costly (macOS spawns a process) overrides it.
    fn read_all(&self) -> AudioReadout {
        AudioReadout {
            speakers: self.volume().and_then(|v| Ok((v, self.muted()?))),
            mic_muted: self.mic_muted(),
        }
    }
}

// ------------------------------------------------------------ real backend

/// The machine's real default speaker and microphone.
pub struct SystemAudio {
    #[cfg(any(windows, target_os = "macos"))]
    inner: backend::Backend,
}

impl SystemAudio {
    pub fn new() -> Self {
        Self {
            #[cfg(any(windows, target_os = "macos"))]
            inner: backend::Backend::new(),
        }
    }
}

impl Default for SystemAudio {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(windows, target_os = "macos"))]
impl AudioControl for SystemAudio {
    fn volume(&self) -> Result<u8, AudioError> {
        self.inner.volume()
    }
    fn set_volume(&self, v: u8) -> Result<(), AudioError> {
        self.inner.set_volume(v.min(100))
    }
    fn muted(&self) -> Result<bool, AudioError> {
        self.inner.muted()
    }
    fn set_muted(&self, m: bool) -> Result<(), AudioError> {
        self.inner.set_muted(m)
    }
    fn mic_muted(&self) -> Result<bool, AudioError> {
        self.inner.mic_muted()
    }
    fn set_mic_muted(&self, m: bool) -> Result<(), AudioError> {
        self.inner.set_mic_muted(m)
    }
    #[cfg(target_os = "macos")]
    fn read_all(&self) -> AudioReadout {
        self.inner.read_all()
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
impl AudioControl for SystemAudio {
    fn volume(&self) -> Result<u8, AudioError> {
        Err(AudioError::Unsupported)
    }
    fn set_volume(&self, _: u8) -> Result<(), AudioError> {
        Err(AudioError::Unsupported)
    }
    fn muted(&self) -> Result<bool, AudioError> {
        Err(AudioError::Unsupported)
    }
    fn set_muted(&self, _: bool) -> Result<(), AudioError> {
        Err(AudioError::Unsupported)
    }
    fn mic_muted(&self) -> Result<bool, AudioError> {
        Err(AudioError::Unsupported)
    }
    fn set_mic_muted(&self, _: bool) -> Result<(), AudioError> {
        Err(AudioError::Unsupported)
    }
}

// ------------------------------------------------------------------- fake

/// One [`AudioControl`] operation, for [`FakeAudio::set_op_error`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FakeOp {
    Volume,
    SetVolume,
    Muted,
    SetMuted,
    MicMuted,
    SetMicMuted,
}

struct FakeState {
    volume: u8,
    muted: bool,
    mic_muted: bool,
    error: Option<AudioError>,
    op_errors: HashMap<FakeOp, AudioError>,
    last_set_volume: Option<u8>,
    last_set_muted: Option<bool>,
    last_set_mic_muted: Option<bool>,
}

/// Test/support double (not a real backend): in-memory [`AudioControl`]. Its
/// `read_all` is the trait default, so per-op failures apply to each part. Starts at volume 50, nothing muted.
/// While an error is set (for everything, or for one [`FakeOp`]) the call
/// fails and the state stays untouched. Successful `set_*` calls are
/// recorded (`last_set_*`) so tests can tell "never called" from "called".
pub struct FakeAudio {
    state: Mutex<FakeState>,
}

impl FakeAudio {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(FakeState {
                volume: 50,
                muted: false,
                mic_muted: false,
                error: None,
                op_errors: HashMap::new(),
                last_set_volume: None,
                last_set_muted: None,
                last_set_mic_muted: None,
            }),
        }
    }

    /// `true` makes every call fail with `Backend("fake failure")`.
    pub fn set_fail(&self, fail: bool) {
        self.set_error(fail.then(|| AudioError::Backend("fake failure".into())));
    }

    /// Makes every call fail with this error, or works again for `None`.
    pub fn set_error(&self, error: Option<AudioError>) {
        self.lock().error = error;
    }

    /// Makes only `op` fail with this error, or works again for `None`.
    pub fn set_op_error(&self, op: FakeOp, error: Option<AudioError>) {
        let mut s = self.lock();
        match error {
            Some(e) => s.op_errors.insert(op, e),
            None => s.op_errors.remove(&op),
        };
    }

    /// Last volume a `set_volume` call stored (already clamped).
    pub fn last_set_volume(&self) -> Option<u8> {
        self.lock().last_set_volume
    }

    pub fn last_set_muted(&self) -> Option<bool> {
        self.lock().last_set_muted
    }

    pub fn last_set_mic_muted(&self) -> Option<bool> {
        self.lock().last_set_mic_muted
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read<T>(&self, op: FakeOp, f: impl FnOnce(&FakeState) -> T) -> Result<T, AudioError> {
        let s = self.lock();
        match s.error.as_ref().or_else(|| s.op_errors.get(&op)) {
            Some(e) => Err(e.clone()),
            None => Ok(f(&s)),
        }
    }

    fn write(&self, op: FakeOp, f: impl FnOnce(&mut FakeState)) -> Result<(), AudioError> {
        let mut s = self.lock();
        match s.error.as_ref().or_else(|| s.op_errors.get(&op)) {
            Some(e) => Err(e.clone()),
            None => {
                f(&mut s);
                Ok(())
            }
        }
    }
}

impl Default for FakeAudio {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioControl for FakeAudio {
    fn volume(&self) -> Result<u8, AudioError> {
        self.read(FakeOp::Volume, |s| s.volume)
    }
    fn set_volume(&self, v: u8) -> Result<(), AudioError> {
        self.write(FakeOp::SetVolume, |s| {
            s.volume = v.min(100);
            s.last_set_volume = Some(s.volume);
        })
    }
    fn muted(&self) -> Result<bool, AudioError> {
        self.read(FakeOp::Muted, |s| s.muted)
    }
    fn set_muted(&self, m: bool) -> Result<(), AudioError> {
        self.write(FakeOp::SetMuted, |s| {
            s.muted = m;
            s.last_set_muted = Some(m);
        })
    }
    fn mic_muted(&self) -> Result<bool, AudioError> {
        self.read(FakeOp::MicMuted, |s| s.mic_muted)
    }
    fn set_mic_muted(&self, m: bool) -> Result<(), AudioError> {
        self.write(FakeOp::SetMicMuted, |s| {
            s.mic_muted = m;
            s.last_set_mic_muted = Some(m);
        })
    }
}

// ---------------------------------------------------------------- helpers

/// Core Audio scalar (0.0..=1.0) to percent, rounded; out-of-range and NaN
/// are clamped.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn scalar_to_percent(s: f32) -> u8 {
    if s.is_nan() {
        return 0;
    }
    (s.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn percent_to_scalar(p: u8) -> f32 {
    f32::from(p.min(100)) / 100.0
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn system_read_all_spawns_osascript_once() {
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let sys = SystemAudio {
            inner: backend::Backend::with_runner(Box::new(move |_| {
                c.fetch_add(1, Ordering::SeqCst);
                Ok("output volume:30, input volume:0, alert volume:100, output muted:true".into())
            })),
        };
        let r = sys.read_all();
        assert_eq!(r.speakers, Ok((30, true)));
        assert_eq!(r.mic_muted, Ok(true));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_percent_conversion_rounds_and_clamps() {
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.495), 50);
        assert_eq!(scalar_to_percent(0.994), 99);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(1.7), 100);
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(scalar_to_percent(f32::NAN), 0);
        for p in 0..=100u8 {
            assert_eq!(scalar_to_percent(percent_to_scalar(p)), p);
        }
        assert_eq!(percent_to_scalar(200), 1.0);
    }
}
