//! What an output device plays: the sound of the phone at the rate and with the channels it wants.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::RATE;
use crate::buffer::Buffer;
use crate::resample::Resampler;

#[derive(Default)]
pub struct Playback(Mutex<Buffer>);

impl Playback {
    fn lock(&self) -> MutexGuard<'_, Buffer> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, samples: &[f32]) {
        self.lock().push(samples);
    }

    /// The phone did not record this many samples before those that are pushed next.
    pub fn skipped(&self, count: usize) {
        self.lock().skipped(count);
    }

    /// Forgets everything: another phone comes, or none.
    pub fn clear(&self) {
        self.lock().clear();
    }
}

/// One output device that is open.
pub struct Feed {
    resampler: Resampler,
    channels: usize,
    started: bool,
}

impl Feed {
    pub fn new(rate: u32, channels: u16) -> Self {
        Self {
            resampler: Resampler::new(RATE, rate),
            channels: usize::from(channels).max(1),
            started: false,
        }
    }

    /// Fills a block of the device, whose channels are interleaved.
    pub fn fill(&mut self, from: &Playback, block: &mut [f32]) {
        let needed = self.resampler.needs(block.len() / self.channels);
        let mut buffer = from.lock();
        if !std::mem::replace(&mut self.started, true) {
            buffer.restart(needed);
        }
        buffer.play(needed);
        let speed = buffer.speed();
        let mut count = 0;
        for frame in block.chunks_mut(self.channels) {
            let sample = self.resampler.next_sample(speed, || {
                count += 1;
                buffer.next_sample()
            });
            frame.fill(0.0);
            // Left and right; not the ones that surround the listener.
            for channel in frame.iter_mut().take(2) {
                *channel = sample.clamp(-1.0, 1.0);
            }
        }
        buffer.played(count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_left_and_right() {
        for (channels, expected) in [
            (1, &[0.5][..]),
            (2, &[0.5, 0.5]),
            (6, &[0.5, 0.5, 0.0, 0.0, 0.0, 0.0]),
        ] {
            let playback = Playback::default();
            playback.push(&[0.5; 4800]);
            let mut feed = Feed::new(44_100, channels);
            let mut block = vec![9.0; 1000 * usize::from(channels)];
            feed.fill(&playback, &mut block);
            let last = block.chunks(usize::from(channels)).next_back().unwrap();
            for (got, expected) in last.iter().zip(expected) {
                assert!((got - expected).abs() < 1e-3, "{channels}: {last:?}");
            }
        }
    }

    #[test]
    fn a_new_output_begins_softly_and_without_old_sound() {
        let playback = Playback::default();
        playback.push(&[0.5; 4800]);
        Feed::new(48_000, 1).fill(&playback, &mut [0.0; 480]);
        playback.push(&[0.5; 1920]);
        let mut block = [0.0; 960];
        Feed::new(48_000, 1).fill(&playback, &mut block);
        assert!(block.iter().all(|s| *s < 0.501));
        assert!(block[0] < 0.01 && block[959] > 0.499);
        assert_eq!(playback.lock().len(), 1440);
    }

    #[test]
    fn is_silent_without_sound() {
        let playback = Playback::default();
        let mut block = [9.0; 960];
        Feed::new(48_000, 2).fill(&playback, &mut block);
        assert_eq!(block, [0.0; 960]);
        playback.push(&[0.5; 4800]);
        playback.clear();
        Feed::new(48_000, 2).fill(&playback, &mut block);
        assert_eq!(block, [0.0; 960]);
    }
}
