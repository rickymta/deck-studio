//! Evens out the uneven arrival of sound from the phone.
//!
//! It holds back about [`Buffer::target`] of sound. That starts small, grows when sound came too
//! late, and shrinks again when all of it is early. The clocks of the phone and of the output are
//! never quite the same: [`Buffer::speed`] says how much faster to play so that the buffer
//! neither fills up nor runs dry.

use std::collections::VecDeque;

use crate::{MS, RATE};

/// What is left after a block of 10 ms was taken: together the 40 ms it starts with.
const START: usize = 30 * MS;
const MOST: usize = 200 * MS;
/// More than this above the target is dropped: it would only be delay.
const EXCESS: usize = 100 * MS;
/// Silence for longer than this is not late sound, but none.
const OUTAGE: usize = 500 * MS;
/// The target shrinks when there was always more than this.
const SPARE: usize = 25 * MS;
/// How long the buffer is watched before the target shrinks.
const WATCH: usize = 10 * RATE as usize;
/// Speed change per sample that the buffer is away from its target: 0.1 % for 10 ms.
const SPEED: f64 = 0.001 / (10 * MS) as f64;
/// Nobody hears a voice that is this much faster or slower.
const MAX_SPEED: f64 = 0.005;
/// Sound begins, and continues after dropped sound, over this long: no clicks.
const FADE: usize = 5 * MS;
/// Per sample, when sound ends without a warning.
const DECAY: f32 = 0.98;

pub struct Buffer {
    queue: VecDeque<f32>,
    target: usize,
    playing: bool,
    /// How much of the fade-in is done.
    faded: usize,
    last: f32,
    /// What still ended when the sound came back; it goes on below the fade-in.
    tail: f32,
    /// How long nothing has been there to play; `None` before the first sound.
    dry: Option<usize>,
    average: f64,
    lowest: usize,
    watched: usize,
}

impl Default for Buffer {
    fn default() -> Self {
        Self {
            queue: VecDeque::with_capacity(MOST + EXCESS + 100 * MS),
            target: START,
            playing: false,
            faded: 0,
            last: 0.0,
            tail: 0.0,
            dry: None,
            average: 0.0,
            lowest: usize::MAX,
            watched: 0,
        }
    }
}

impl Buffer {
    /// Forgets the sound and what was learned; what plays now still ends softly.
    pub fn clear(&mut self) {
        *self = Self {
            last: self.last,
            ..Self::default()
        };
    }

    /// Begins again for an output that was just opened, and first takes `count`: softly, and
    /// with nothing old.
    pub fn restart(&mut self, count: usize) {
        self.playing = false;
        self.last = 0.0;
        let enough = self.enough(count);
        if self.queue.len() > enough {
            self.drop_oldest(self.queue.len() - enough);
        }
    }

    /// What must be there to begin with a block of this length.
    fn enough(&self, count: usize) -> usize {
        // More than the excess is never there, however long the blocks of the output are.
        self.target + count.min(EXCESS)
    }

    /// The phone did not record for this long: what comes next is not late for that. To be called
    /// before it is pushed.
    pub fn skipped(&mut self, count: usize) {
        if let Some(dry) = &mut self.dry {
            *dry = dry.saturating_sub(count);
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        if let Some(late) = self.dry.take()
            && late <= OUTAGE
        {
            self.target = (self.target + late).min(MOST);
        }
        self.queue.extend(samples);
        if self.queue.len() > self.target + EXCESS {
            self.drop_oldest(self.queue.len() - self.target);
        }
    }

    fn drop_oldest(&mut self, count: usize) {
        for i in 0..FADE.min(self.queue.len() - count) {
            let new = (i + 1) as f32 / (FADE + 1) as f32;
            self.queue[count + i] = self.queue[i] * (1.0 - new) + self.queue[count + i] * new;
        }
        self.queue.drain(..count);
        self.average = self.queue.len() as f64;
    }

    /// To be called before every block that is played, with its length: begins when there is
    /// enough for it and for later.
    pub fn play(&mut self, count: usize) {
        if !self.playing && self.queue.len() >= self.enough(count) {
            self.playing = true;
            self.faded = 0;
            self.tail = self.last;
            self.average = self.queue.len().saturating_sub(count) as f64;
            (self.lowest, self.watched) = (usize::MAX, 0);
        }
    }

    /// The next sample; silence while there is too little.
    pub fn next_sample(&mut self) -> f32 {
        if self.playing {
            if let Some(sample) = self.queue.pop_front() {
                self.faded = (self.faded + 1).min(FADE);
                self.tail *= DECAY;
                let new = self.faded as f32 / FADE as f32;
                self.last = sample * new + self.tail * (1.0 - new);
                return self.last;
            }
            self.playing = false;
            self.dry = Some(0);
        }
        if let Some(dry) = &mut self.dry {
            *dry = dry.saturating_add(1);
        }
        self.last *= DECAY;
        if self.last.abs() < 1e-5 {
            self.last = 0.0;
        }
        self.last
    }

    /// To be called after every block that was played, with its length.
    pub fn played(&mut self, count: usize) {
        if !self.playing {
            return;
        }
        let share = count as f64 / (RATE as usize + count) as f64;
        self.average += (self.queue.len() as f64 - self.average) * share;
        self.lowest = self.lowest.min(self.queue.len());
        self.watched += count;
        if self.watched >= WATCH {
            if self.lowest > SPARE {
                self.target = self.target.saturating_sub((self.lowest - SPARE) / 2);
                self.target = self.target.max(START);
            }
            (self.lowest, self.watched) = (usize::MAX, 0);
        }
    }

    /// Samples to take for each one played, about 1.
    pub fn speed(&self) -> f64 {
        if !self.playing {
            return 1.0;
        }
        let away = (self.average - self.target as f64) * SPEED;
        1.0 + away.clamp(-MAX_SPEED, MAX_SPEED)
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn target(&self) -> usize {
        self.target
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(buffer: &mut Buffer, count: usize) -> Vec<f32> {
        let mut taken = Vec::new();
        while taken.len() < count {
            let block = (count - taken.len()).min(10 * MS);
            buffer.play(block);
            taken.extend((0..block).map(|_| buffer.next_sample()));
            buffer.played(block);
        }
        taken
    }

    #[test]
    fn plays_to_an_output_with_long_blocks() {
        let mut buffer = Buffer::default();
        let mut heard = 0;
        for _ in 0..20 {
            for _ in 0..15 {
                buffer.push(&[1.0; 10 * MS]);
            }
            buffer.play(150 * MS);
            let heard_now = (0..150 * MS).filter(|_| buffer.next_sample() > 0.9);
            heard += heard_now.count();
            buffer.played(150 * MS);
        }
        assert!(heard > 19 * 100 * MS, "{heard}");
    }

    #[test]
    fn waits_for_the_first_40_ms() {
        const BLOCK: usize = 10 * MS;
        let mut buffer = Buffer::default();
        buffer.push(&[1.0; 40 * MS - 1]);
        assert_eq!(take(&mut buffer, BLOCK), [0.0; BLOCK]);
        buffer.push(&[1.0]);
        let taken = take(&mut buffer, BLOCK);
        assert_eq!(buffer.speed(), 1.0);
        assert!(taken[0] > 0.0 && taken[0] < 0.01, "fades in: {}", taken[0]);
        assert!(taken[FADE..].iter().all(|s| *s == 1.0));
    }

    #[test]
    fn ends_and_goes_on_without_a_click() {
        let mut buffer = Buffer::default();
        buffer.push(&[1.0; 40 * MS]);
        let mut all = take(&mut buffer, 40 * MS + 960);
        assert_eq!(*all.last().unwrap(), 0.0);
        buffer.push(&vec![1.0; MOST]);
        all.extend(take(&mut buffer, 960));
        let jump = |w: &[f32]| (w[1] - w[0]).abs();
        assert!(all.windows(2).map(jump).fold(0.0, f32::max) <= 0.021);
    }

    #[test]
    fn sound_that_is_back_at_once_does_not_click() {
        for gap in [1, 3, 20, 100] {
            let mut buffer = Buffer::default();
            buffer.push(&[1.0; 40 * MS]);
            let mut all = take(&mut buffer, 40 * MS + gap);
            buffer.push(&[1.0; 60 * MS]);
            all.extend(take(&mut buffer, 960));
            let jump = |w: &[f32]| (w[1] - w[0]).abs();
            let most = all.windows(2).map(jump).fold(0.0, f32::max);
            assert!(most <= 0.021, "{gap}: {most}");
            assert!(all.iter().all(|s| *s <= 1.0), "{gap}");
        }
    }

    #[test]
    fn late_sound_makes_it_longer_but_an_outage_does_not() {
        let mut buffer = Buffer::default();
        buffer.push(&[1.0; 40 * MS]);
        take(&mut buffer, 100 * MS);
        buffer.push(&[1.0; 10 * MS]);
        assert_eq!(buffer.target(), START + 60 * MS);

        let mut buffer = Buffer::default();
        buffer.push(&[1.0; 40 * MS]);
        take(&mut buffer, 40 * MS + OUTAGE + 1);
        buffer.push(&[1.0; 10 * MS]);
        assert_eq!(buffer.target(), START);
    }

    #[test]
    fn what_was_never_recorded_is_not_late() {
        let mut buffer = Buffer::default();
        buffer.push(&[1.0; 40 * MS]);
        take(&mut buffer, 300 * MS);
        buffer.skipped(250 * MS);
        buffer.push(&[1.0; 10 * MS]);
        assert_eq!(buffer.target(), START + 10 * MS);
    }

    #[test]
    fn silence_before_the_first_sound_does_not_count() {
        let mut buffer = Buffer::default();
        take(&mut buffer, 100 * MS);
        buffer.push(&[1.0; 10 * MS]);
        assert_eq!(buffer.target(), START);
    }

    #[test]
    fn never_grows_without_limit() {
        let mut buffer = Buffer::default();
        for _ in 0..1000 {
            buffer.push(&[1.0; 100 * MS]);
            assert!(buffer.len() <= MOST + EXCESS);
        }
        for _ in 0..100 {
            take(&mut buffer, 300 * MS);
            buffer.push(&vec![1.0; 100 * MS]);
            assert!(buffer.target() <= MOST);
        }
    }

    #[test]
    fn dropping_does_not_click() {
        let wave = |i: usize| (i as f32 * 0.01).sin();
        let mut buffer = Buffer::default();
        let sound: Vec<f32> = (0..START + EXCESS + 10 * MS).map(wave).collect();
        buffer.push(&sound);
        assert_eq!(buffer.len(), START);
        let taken: Vec<f32> = buffer.queue.iter().copied().collect();
        assert!(taken.windows(2).all(|w| (w[1] - w[0]).abs() < 0.03));
    }

    /// A phone whose clock is `drift` faster, for `seconds`; sound comes `late(i)` ms late.
    /// Returns the buffer and how often nothing was there in the second half.
    fn run(drift: f64, seconds: usize, late: impl Fn(usize) -> f64) -> (Buffer, usize) {
        const BLOCK: usize = 10 * MS;
        let mut buffer = Buffer::default();
        let (mut sent, mut position, mut dry) = (0, 0.0, 0);
        for block in 0..seconds * 100 {
            let now = block as f64 * 10.0;
            // Frames arrive in order: one that is late holds up those behind it.
            while sent as f64 * 10.0 / (1.0 + drift) + late(sent) <= now {
                buffer.push(&[0.5; BLOCK]);
                sent += 1;
            }
            position += BLOCK as f64 * buffer.speed();
            let count = position as usize;
            position -= count as f64;
            let playing = buffer.playing;
            take(&mut buffer, count);
            if playing && !buffer.playing && block > seconds * 50 {
                dry += 1;
            }
        }
        (buffer, dry)
    }

    #[test]
    fn follows_the_clock_of_the_phone() {
        for drift in [-0.0005, -0.0001, 0.0, 0.0001, 0.0005] {
            let (buffer, dry) = run(drift, 300, |_| 0.0);
            assert_eq!(dry, 0, "{drift}");
            assert_eq!(buffer.target(), START, "{drift}");
            let away = buffer.average - START as f64;
            assert!(away.abs() < (10 * MS) as f64, "{drift}: {away}");
            // Sound comes and goes in blocks, so the speed swings a little: far less than one hears.
            assert!((buffer.speed() - 1.0 - drift).abs() < 0.001, "{drift}");
        }
    }

    #[test]
    fn learns_how_late_the_network_is_and_forgets_it() {
        // Every second one frame comes 90 ms late.
        let bad = |i: usize| if i % 100 == 50 { 90.0 } else { 0.0 };
        let (buffer, dry) = run(0.0001, 100, bad);
        assert_eq!(dry, 0);
        assert!(buffer.target() > START && buffer.target() <= MOST);

        let (buffer, dry) = run(0.0001, 300, |i| if i < 3000 { bad(i) } else { 0.0 });
        assert_eq!(dry, 0);
        assert_eq!(buffer.target(), START);
    }
}
