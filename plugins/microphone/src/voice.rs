//! Gain, mute and level of the sound, before it is played.

use crate::MS;

/// The limiter looks this far ahead.
const AHEAD: usize = 2 * MS;
/// Nothing is louder: a little room for what the resampler adds.
const CEILING: f32 = 0.9;
/// Per sample: the limiter lets go over about 100 ms.
const RELEASE: f32 = 1.0 / (100 * MS) as f32;
/// Per sample: gain and mute change over a few ms.
const CHANGE: f32 = 1.0 / (3 * MS) as f32;
/// Quieter than this many dB below full scale is level 0.
const QUIET: f32 = 60.0;

pub struct Voice {
    wanted: f32,
    gain: f32,
    /// The last samples, waiting for the limiter; how loud each may be; and the turn-down.
    waiting: [f32; AHEAD],
    allowed: [f32; AHEAD],
    down: [f32; AHEAD],
    next: usize,
    released: f32,
    peak: f32,
}

impl Voice {
    /// `gain` is 1 for unchanged and 0 for muted.
    pub fn new(gain: f32) -> Self {
        Self {
            wanted: gain,
            gain,
            waiting: [0.0; AHEAD],
            allowed: [1.0; AHEAD],
            down: [1.0; AHEAD],
            next: 0,
            released: 1.0,
            peak: 0.0,
        }
    }

    pub fn set_gain(&mut self, gain: f32) {
        self.wanted = gain;
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        for sample in samples {
            self.gain += (self.wanted - self.gain) * CHANGE;
            if (self.wanted - self.gain).abs() < 1e-4 {
                self.gain = self.wanted;
            }
            let new = *sample * self.gain;
            let old = std::mem::replace(&mut self.waiting[self.next], new);
            self.allowed[self.next] = (CEILING / new.abs().max(CEILING)).min(1.0);
            // Turned down for the loudest sample that waits, and back up slowly. The mean of that
            // has no steps, and for each sample all its parts were low enough.
            let lowest = self.allowed.iter().copied().fold(1.0, f32::min);
            self.released = lowest.min(self.released + (1.0 - self.released) * RELEASE);
            // The old sample was still waiting for every one of these.
            let down = self.down.iter().sum::<f32>() / AHEAD as f32;
            self.down[self.next] = self.released;
            self.next = (self.next + 1) % AHEAD;
            *sample = (old * down).clamp(-CEILING, CEILING);
            self.peak = self.peak.max(sample.abs());
        }
    }

    /// The loudness since the last call: 0–100.
    pub fn take_level(&mut self) -> u8 {
        level(std::mem::take(&mut self.peak))
    }
}

fn level(peak: f32) -> u8 {
    if peak <= 0.0 {
        return 0;
    }
    // The ceiling is the most there can be: 100.
    let below = 20.0 * (peak / CEILING).log10();
    ((1.0 + below / QUIET) * 100.0).round().clamp(0.0, 100.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(level: f32, count: usize) -> Vec<f32> {
        (0..count)
            .map(|i| (i as f32 * 0.13).sin() * level)
            .collect()
    }

    fn loudest(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |a, b| a.max(b.abs()))
    }

    #[test]
    fn leaves_ordinary_sound_alone() {
        let input = tone(0.5, 4800);
        let mut output = input.clone();
        Voice::new(1.0).process(&mut output);
        for (a, b) in input.iter().zip(&output[AHEAD..]) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn never_clips() {
        let mut voice = Voice::new(4.0);
        // Before the last clamp, which is only for rounding.
        let mut sound = tone(1.0, 480);
        sound.splice(0..0, [0.0; 480]);
        sound.extend([1.0, -1.0, 0.0, 0.01, 1.0]);
        sound.extend(tone(0.05, 4800));
        let input = sound.clone();
        voice.process(&mut sound);
        assert!(loudest(&sound) <= CEILING);
        // The turn-down has no steps.
        let down: Vec<f32> = input
            .iter()
            .zip(&sound[AHEAD..])
            .filter(|(before, _)| before.abs() > 0.02)
            .map(|(before, after)| after / (before * 4.0))
            .collect();
        assert!(down.iter().all(|d| (0.0..=1.001).contains(d)));
        assert!(down.iter().any(|d| *d < 0.3));
    }

    #[test]
    fn the_limiter_is_low_enough_without_the_clamp() {
        for position in 0..3 * AHEAD {
            let mut voice = Voice::new(1.0);
            let mut sound = vec![0.1; 6 * AHEAD];
            sound[position] = 1.0;
            voice.process(&mut sound);
            // Clamped to the ceiling it would be exactly that; turned down it is, too, but its
            // neighbours are lower than before.
            assert!(sound[position + AHEAD - 1] < 0.0951, "{position}");
            assert!((sound[position + AHEAD] - CEILING).abs() < 0.001);
        }
    }

    #[test]
    fn mutes_softly() {
        let mut voice = Voice::new(1.0);
        voice.process(&mut [0.5; 480]);
        voice.set_gain(0.0);
        let mut sound = [0.5; 4800];
        voice.process(&mut sound);
        assert!(sound.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert_eq!(sound[4799], 0.0);
        voice.take_level();
        voice.process(&mut [0.5; 480]);
        assert_eq!(voice.take_level(), 0);
    }

    #[test]
    fn levels() {
        assert_eq!(level(0.0), 0);
        assert_eq!(level(0.0001), 0);
        assert_eq!(level(CEILING), 100);
        assert_eq!(level(CEILING / 31.62), 50);
        let mut voice = Voice::new(1.0);
        voice.process(&mut tone(0.5, 480));
        assert!(voice.take_level() > 80);
        assert_eq!(voice.take_level(), 0);
    }
}
