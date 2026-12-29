//! DeckStudio's own microphone in Windows, a driver that plays what is written to it into every
//! recording. See `drivers/microphone/src/interface.h`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::playback::{Feed, Playback};
use crate::{MS, RATE, hurry};

/// The version of the interface that this plugin speaks.
pub const VERSION: u32 = 1;
/// So much sound waits in the driver: enough for a thread that Windows wakes late.
const LEVEL: usize = 25 * MS;
/// The driver takes no more at once.
const MAX_WRITE: usize = 100 * MS;
/// How often the driver is asked.
const POLL: Duration = Duration::from_millis(10);

pub const MISSING: &str = "The DeckStudio microphone is not installed. Restart the computer first. If that does not help, remove the Microphone plugin and install it once more. Until then a virtual cable is needed.";
pub const OTHER_VERSION: &str = "The DeckStudio microphone belongs to another version. Remove the Microphone plugin and install it again.";

/// `DSMIC_STATUS`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub version: u32,
    /// Whether a program records now.
    pub recording: u32,
    /// Samples that wait to be recorded.
    pub pending: u32,
    pub dropped: u32,
    /// Samples that were recorded since the recording began.
    pub consumed: u64,
}

pub trait Device: Send + 'static {
    fn status(&self) -> Result<Status, String>;
    fn write(&self, samples: &[i16]) -> Result<(), String>;
}

/// How many samples are to be written when so many wait.
fn missing(waiting: u32) -> usize {
    LEVEL.saturating_sub(waiting as usize).min(MAX_WRITE)
}

/// Decides what to write. Filling up to a level, instead of writing as much as was recorded,
/// keeps the delay the same however late it is called.
#[derive(Default)]
struct Pace {
    /// For this recording; a new one begins without the sound that waited before.
    feed: Option<Feed>,
    consumed: u64,
}

impl Pace {
    fn next(&mut self, status: Status, playback: &Playback) -> Vec<i16> {
        if status.recording == 0 || status.consumed < self.consumed {
            self.feed = None;
        }
        self.consumed = status.consumed;
        if status.recording == 0 {
            return Vec::new();
        }
        let mut block = vec![0.0; missing(status.pending)];
        if !block.is_empty() {
            let feed = self.feed.get_or_insert_with(|| Feed::new(RATE, 1));
            feed.fill(playback, &mut block);
        }
        // It is between -1 and 1.
        block
            .iter()
            .map(|sample| (sample * f32::from(i16::MAX)) as i16)
            .collect()
    }
}

/// Plays into the driver until it is dropped.
pub struct Player {
    failure: Arc<Mutex<Option<String>>>,
    end: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    pub fn start(device: impl Device, playback: Arc<Playback>) -> Self {
        let failure = Arc::<Mutex<Option<String>>>::default();
        let end = Arc::<AtomicBool>::default();
        let (failed, ended) = (failure.clone(), end.clone());
        let thread = thread::spawn(move || {
            hurry();
            if let Err(e) = play(&device, &playback, &ended) {
                *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
            }
        });
        Self {
            failure,
            end,
            thread: Some(thread),
        }
    }
}

fn play(device: &impl Device, playback: &Playback, end: &AtomicBool) -> Result<(), String> {
    let mut pace = Pace::default();
    while !end.load(Ordering::Relaxed) {
        let samples = pace.next(device.status()?, playback);
        if !samples.is_empty() {
            device.write(&samples)?;
        }
        thread::sleep(POLL);
    }
    Ok(())
}

impl crate::player::Stream for Player {
    fn failure(&self) -> Option<String> {
        let failure = self.failure.lock();
        failure.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.end.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // It has reported why if it panicked.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Stream;
    use std::time::Instant;

    fn status(recording: bool, pending: usize, consumed: u64) -> Status {
        Status {
            version: VERSION,
            recording: recording.into(),
            pending: pending as u32,
            dropped: 0,
            consumed,
        }
    }

    #[test]
    fn fills_up_to_the_level_and_no_higher() {
        let (mut pace, playback) = (Pace::default(), Playback::default());
        let mut waiting = 0;
        let mut consumed = 0;
        // Every 10 ms, once 40 ms late.
        for late in [10, 10, 40, 10, 10, 10] {
            let written = pace.next(status(true, waiting, consumed), &playback);
            waiting += written.len();
            assert_eq!(waiting, LEVEL);
            let recorded = waiting.min(late * MS);
            waiting -= recorded;
            consumed += recorded as u64;
        }
        assert_eq!(
            pace.next(status(true, LEVEL + 5, consumed), &playback),
            [0_i16; 0]
        );
        // The driver would refuse more.
        assert!(missing(0) <= MAX_WRITE);
    }

    #[test]
    fn nobody_records_nothing_is_written() {
        let (mut pace, playback) = (Pace::default(), Playback::default());
        playback.push(&[0.5; 4800]);
        assert_eq!(pace.next(status(false, 0, 0), &playback), [0_i16; 0]);
    }

    #[test]
    fn a_new_recording_begins_softly() {
        for noticed in [true, false] {
            let (mut pace, playback) = (Pace::default(), Playback::default());
            playback.push(&[0.5; 2400]);
            let mut last = 0;
            for consumed in 0..4 {
                playback.push(&[0.5; LEVEL]);
                let block = pace.next(status(true, 0, consumed * LEVEL as u64), &playback);
                last = *block.last().unwrap();
            }
            assert!(last > 16_000, "{last}");
            if noticed {
                pace.next(status(false, 0, 9600), &playback);
            }
            let first = pace.next(status(true, 0, 0), &playback)[0];
            assert!(first < 400, "{first}");
        }
    }

    /// Records at the pace of the clock.
    struct Fake {
        began: Instant,
        written: Arc<Mutex<Vec<i16>>>,
        gone: Arc<AtomicBool>,
    }

    impl Device for Fake {
        fn status(&self) -> Result<Status, String> {
            if self.gone.load(Ordering::Relaxed) {
                return Err("gone".to_owned());
            }
            let written = self.written.lock().unwrap().len();
            let recorded = self.began.elapsed().as_millis() as usize * MS;
            let consumed = recorded.min(written);
            Ok(status(true, written - consumed, consumed as u64))
        }

        fn write(&self, samples: &[i16]) -> Result<(), String> {
            self.written.lock().unwrap().extend(samples);
            Ok(())
        }
    }

    #[test]
    fn plays_until_the_driver_is_gone() {
        let (written, gone) = (Arc::<Mutex<_>>::default(), Arc::<AtomicBool>::default());
        let device = Fake {
            began: Instant::now(),
            written: written.clone(),
            gone: gone.clone(),
        };
        let playback = Arc::<Playback>::default();
        let player = Player::start(device, playback.clone());
        for _ in 0..20 {
            playback.push(&[0.5; 480]);
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(player.failure(), None);
        assert!(written.lock().unwrap().iter().any(|s| *s > 16_000));
        gone.store(true, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(player.failure().as_deref(), Some("gone"));
    }

    #[test]
    fn ends_when_it_is_dropped() {
        let written = Arc::<Mutex<Vec<i16>>>::default();
        let device = Fake {
            began: Instant::now(),
            written: written.clone(),
            gone: Arc::default(),
        };
        drop(Player::start(device, Arc::default()));
        // The device went with it.
        assert_eq!(Arc::strong_count(&written), 1);
    }
}
