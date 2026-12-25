//! What the computer is playing, as PCM ("loopback" capture of the default speakers).

use std::sync::atomic::AtomicBool;

use crate::AudioError;

/// Every [`LoopbackSource`] delivers this rate, whatever the device runs at.
pub const SAMPLE_RATE: u32 = 48_000;
/// Interleaved left and right.
pub const CHANNELS: u16 = 2;

/// A blocking source of what the computer plays. Implementations never panic.
pub trait LoopbackSource: Send + Sync {
    /// Whether this platform can capture at all.
    fn supported(&self) -> bool;

    /// Calls `sink` once with nothing when the capture works, then
    /// hands interleaved 16-bit samples ([`SAMPLE_RATE`], [`CHANNELS`]) to `sink` until `stop`
    /// is set, the default device changes (both `Ok`) or it fails. Nothing is delivered while
    /// nothing plays. Run it on a thread of its own; call it again to go on.
    fn run(&self, stop: &AtomicBool, sink: &mut dyn FnMut(&[i16])) -> Result<(), AudioError>;
}

/// The machine's default speakers (Windows only so far).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemLoopback;

#[cfg(windows)]
impl LoopbackSource for SystemLoopback {
    fn supported(&self) -> bool {
        true
    }

    fn run(&self, stop: &AtomicBool, sink: &mut dyn FnMut(&[i16])) -> Result<(), AudioError> {
        crate::win_loopback::run(stop, sink)
    }
}

#[cfg(not(windows))]
impl LoopbackSource for SystemLoopback {
    fn supported(&self) -> bool {
        false
    }

    fn run(&self, _: &AtomicBool, _: &mut dyn FnMut(&[i16])) -> Result<(), AudioError> {
        Err(AudioError::Unsupported)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use rodio::Source;

    use super::*;

    /// Plays a very quiet tone on the real speakers and listens to it.
    #[test]
    #[ignore = "needs an audio device"]
    fn captures_what_is_playing() {
        let out = rodio::DeviceSinkBuilder::open_default_sink().expect("speakers");
        out.mixer().add(
            rodio::source::SineWave::new(440.0)
                .take_duration(Duration::from_secs(3))
                .amplify(0.004),
        );
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        let (mut samples, mut peak) = (0usize, 0u16);
        // On a thread of its own, as documented: the player owns this one's COM mode.
        std::thread::scope(|s| {
            s.spawn(|| {
                SystemLoopback.run(&stop, &mut |pcm| {
                    samples += pcm.len();
                    peak = pcm.iter().fold(peak, |p, s| p.max(s.unsigned_abs()));
                    if started.elapsed() > Duration::from_secs(2) {
                        stop.store(true, Ordering::Relaxed);
                    }
                })
            })
            .join()
            .expect("no panic")
            .expect("capture");
        });
        let seconds = samples as f64 / f64::from(SAMPLE_RATE) / f64::from(CHANNELS);
        let real = started.elapsed().as_secs_f64();
        println!("{seconds:.2} s of audio in {real:.2} s, peak {peak}");
        assert!(
            (real - 0.6..real + 0.2).contains(&seconds),
            "{seconds} s captured in {real} s"
        );
        assert!(peak > 0, "only silence was captured");
    }
}
