//! Changes the sample rate, by any factor that may change a little all the time.

use std::f64::consts::PI;

/// Samples that one output sample is made of.
const TAPS: usize = 32;
const PHASES: usize = 256;

pub struct Resampler {
    /// `TAPS` weights for each of `PHASES + 1` positions between two samples.
    weights: Vec<[f32; TAPS]>,
    /// Input samples for each output sample, before `speed`.
    step: f64,
    /// The last `TAPS` samples, twice, so that they are always in one piece.
    history: [f32; 2 * TAPS],
    next: usize,
    position: f64,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let step = f64::from(from) / f64::from(to.max(1));
        // Below half of the lower rate, or it would come back as another tone.
        let cutoff = 0.95 * (1.0 / step).min(1.0);
        let weights = (0..=PHASES)
            .map(|phase| {
                let at = |tap: usize| {
                    let x = tap as f64 - (TAPS / 2 - 1) as f64 - phase as f64 / PHASES as f64;
                    let window = {
                        let y = (x / (TAPS / 2) as f64).clamp(-1.0, 1.0) * PI;
                        0.42 + 0.5 * y.cos() + 0.08 * (2.0 * y).cos()
                    };
                    let y = PI * x * cutoff;
                    window * if y.abs() < 1e-9 { 1.0 } else { y.sin() / y }
                };
                let sum: f64 = (0..TAPS).map(at).sum();
                std::array::from_fn(|tap| (at(tap) / sum) as f32)
            })
            .collect();
        Self {
            weights,
            step,
            history: [0.0; 2 * TAPS],
            next: 0,
            position: 0.0,
        }
    }

    /// About how many input samples `count` output samples take.
    pub fn needs(&self, count: usize) -> usize {
        (count as f64 * self.step).ceil() as usize
    }

    /// One output sample; calls `input` for as many samples as it needs.
    pub fn next_sample(&mut self, speed: f64, mut input: impl FnMut() -> f32) -> f32 {
        self.position += self.step * speed;
        while self.position >= 1.0 {
            self.position -= 1.0;
            let sample = input();
            self.history[self.next] = sample;
            self.history[self.next + TAPS] = sample;
            self.next = (self.next + 1) % TAPS;
        }
        let phase = self.position * PHASES as f64;
        let (index, between) = (phase as usize, phase.fract() as f32);
        let history = &self.history[self.next..self.next + TAPS];
        let (a, b) = (&self.weights[index], &self.weights[index + 1]);
        history
            .iter()
            .zip(a.iter().zip(b))
            .map(|(sample, (a, b))| sample * (a + (b - a) * between))
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, frequency: f64) -> impl FnMut() -> f32 {
        let mut i = 0.0;
        move || {
            i += 1.0;
            (2.0 * PI * frequency * i / rate).sin() as f32
        }
    }

    /// What is left after the best fitting tone is taken away, and the level of that tone.
    fn fit(samples: &[f32], rate: f64, frequency: f64) -> (f64, f64) {
        let turn = |i: usize| 2.0 * PI * frequency * i as f64 / rate;
        let scale = 2.0 / samples.len() as f64;
        let part = |f: fn(f64) -> f64| {
            let sum = samples.iter().enumerate();
            sum.map(|(i, s)| f64::from(*s) * f(turn(i))).sum::<f64>() * scale
        };
        let (s, c) = (part(f64::sin), part(f64::cos));
        let rest = samples.iter().enumerate().map(|(i, x)| {
            let rest = f64::from(*x) - s * turn(i).sin() - c * turn(i).cos();
            rest * rest
        });
        let rest = (rest.sum::<f64>() * scale).sqrt();
        (rest, s.hypot(c))
    }

    #[test]
    fn keeps_a_tone_at_every_rate_and_speed() {
        for (to, speed) in [
            (48_000, 1.0),
            (48_000, 1.000_1),
            (44_100, 0.999),
            (96_000, 1.005),
            (16_000, 1.0),
        ] {
            let mut resampler = Resampler::new(48_000, to);
            let mut input = tone(48_000.0, 1000.0);
            let mut next = || resampler.next_sample(speed, &mut input);
            for _ in 0..1000 {
                next();
            }
            // A whole number of periods, whatever the speed.
            let heard = 1000.0 * speed;
            let count = (f64::from(to) * 200.0 / heard).round() as usize;
            let samples: Vec<f32> = (0..count).map(|_| next()).collect();
            let (rest, level) = fit(&samples, f64::from(to), heard);
            assert!((level - 1.0).abs() < 0.01, "{to} {speed}: {level}");
            assert!(rest < 0.001, "{to} {speed}: {rest}");
        }
    }

    #[test]
    fn takes_away_what_the_lower_rate_cannot_carry() {
        let mut resampler = Resampler::new(48_000, 16_000);
        let mut input = tone(48_000.0, 12_000.0);
        let samples: Vec<f32> = (0..4000)
            .map(|_| resampler.next_sample(1.0, &mut input))
            .collect();
        let loudest = samples[100..].iter().fold(0.0_f32, |a, b| a.max(b.abs()));
        assert!(loudest < 0.01, "{loudest}");
    }
}
