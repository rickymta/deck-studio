//! Listens to "CABLE Output" while a phone is the microphone, and says how loud it is, where
//! sound is missing and how late it comes. It keeps loudness only, never the sound itself.
//!
//! `cargo run --release -p deckstudio-microphone --example listen -- [seconds] [reference]`
//!
//! `reference` is the beginning of the name of another microphone in the same room: how much later
//! the same noises come out of the cable is the delay.

#[cfg(not(windows))]
fn main() {
    println!("Windows only");
}

#[cfg(windows)]
fn main() {
    windows::main();
}

#[cfg(windows)]
mod windows {
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use deckstudio_microphone::hurry;

    /// Missing sound is silence without any noise, for at least this many ms.
    const GAP: usize = 5;
    /// The delay is looked for up to this many ms.
    const MOST: usize = 1000;

    /// The loudest sample of every ms, by the time since the start.
    type Loudness = Arc<Mutex<Vec<f32>>>;

    fn listen(name: &str, start: Instant) -> Result<(cpal::Stream, Loudness), String> {
        let text = |e: cpal::Error| e.to_string();
        let mut devices = cpal::default_host().input_devices().map_err(text)?;
        let wanted = name.to_lowercase();
        let device = devices
            .find(|d| {
                d.description()
                    .is_ok_and(|d| d.name().to_lowercase().starts_with(&wanted))
            })
            .ok_or(format!("There is no microphone “{name}”."))?;
        let config = device.default_input_config().map_err(text)?;
        let rate = f64::from(config.sample_rate());
        let channels = usize::from(config.channels());
        let loudness = Loudness::default();
        let to = loudness.clone();
        let mut urgent = false;
        // What the clock of the recording said, and how long after the start that was.
        let clock = Arc::new(OnceLock::<(cpal::StreamInstant, Duration)>::new());
        let origin = clock.clone();
        let mut next: Option<f64> = None;
        let stream = device
            .build_input_stream(
                config.into(),
                move |block: &[f32], info: &cpal::InputCallbackInfo| {
                    if !std::mem::replace(&mut urgent, true) {
                        hurry();
                    }
                    let Some((zero, after)) = origin.get() else {
                        return;
                    };
                    let since = info.timestamp().capture.checked_duration_since(*zero);
                    let Some(since) = since else {
                        return;
                    };
                    // The times of the blocks are not exact: they follow each other unless one
                    // is clearly missing.
                    let stamp = (*after + since).as_secs_f64();
                    let at = next.filter(|n| (n - stamp).abs() < 0.005).unwrap_or(stamp);
                    next = Some(at + (block.len() / channels) as f64 / rate);
                    let mut loudness = to.lock().unwrap();
                    for (i, frame) in block.chunks(channels).enumerate() {
                        let ms = ((at + i as f64 / rate) * 1000.0) as usize;
                        if loudness.len() <= ms {
                            // A hole in the recording itself is not silence.
                            loudness.resize(ms + 1, f32::NAN);
                        }
                        loudness[ms] = loudness[ms].max(frame[0].abs());
                    }
                },
                |e| println!("the recording itself has a gap: {e}"),
                None,
            )
            .map_err(text)?;
        let _ = clock.set((stream.now(), start.elapsed()));
        stream.play().map_err(text)?;
        Ok((stream, loudness))
    }

    fn decibels(level: f32) -> f32 {
        20.0 * level.max(1e-6).log10()
    }

    fn loudest(second: &[f32]) -> f32 {
        second.iter().copied().fold(0.0, f32::max)
    }

    /// What is there most of the time, such as a fan: a knock or a word does not change it much.
    fn steady(second: &[f32]) -> f32 {
        let mut sorted: Vec<f32> = second.iter().copied().filter(|l| !l.is_nan()).collect();
        sorted.sort_by(f32::total_cmp);
        sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
    }

    /// By how many ms `late` is behind `early`, and how alike they are then (at most 1).
    fn delay(early: &[f32], late: &[f32]) -> Option<(usize, f32)> {
        let count = early.len().min(late.len()).checked_sub(MOST)?;
        let normal = |part: &[f32]| {
            let part: Vec<f32> = part.iter().map(|l| decibels(l.max(1e-6))).collect();
            let mean = part.iter().sum::<f32>() / part.len() as f32;
            let size = part.iter().map(|l| (l - mean).powi(2)).sum::<f32>().sqrt();
            part.iter()
                .map(|l| (l - mean) / size.max(1e-6))
                .collect::<Vec<_>>()
        };
        let first = normal(&early[..count]);
        (0..MOST)
            .map(|by| {
                let second = normal(&late[by..by + count]);
                (by, first.iter().zip(&second).map(|(a, b)| a * b).sum())
            })
            .max_by(|a: &(usize, f32), b| a.1.total_cmp(&b.1))
    }

    pub fn main() {
        let argument = |i| std::env::args().nth(i);
        let seconds: usize = argument(1).map_or(30, |a| a.parse().expect("a number"));
        let start = Instant::now();
        let open = |name: &str| match listen(name, start) {
            Ok(open) => open,
            Err(e) => {
                println!("{e}");
                std::process::exit(1);
            }
        };
        let (_cable, cable) = open("cable output");
        let reference = argument(2).map(|name| open(&name));

        // Every 10 s one line; a second is written down once all of it has arrived.
        for part in 1..=seconds.div_ceil(10) {
            let end = (part * 10).min(seconds);
            let ready = Duration::from_secs(end as u64) + Duration::from_millis(500);
            thread::sleep(ready.saturating_sub(start.elapsed()));
            let each = |of: &Loudness, level: fn(&[f32]) -> f32| {
                let seconds: Vec<String> = of.lock().unwrap()[..]
                    .chunks(1000)
                    .take(end)
                    .skip((part - 1) * 10)
                    .map(|s| format!("{:.0}", decibels(level(s))))
                    .collect();
                seconds.join(" ")
            };
            println!("{end:>4} s, loudest (dB): {}", each(&cable, loudest));
            println!("             steady: {}", each(&cable, steady));
            if let Some((_, reference)) = &reference {
                println!("          reference: {}", each(reference, loudest));
                println!("   reference steady: {}", each(reference, steady));
            }
        }

        let cable = std::mem::take(&mut *cable.lock().unwrap());
        // The device needs a moment at first.
        let cable = &cable[1000.min(cable.len())..];
        let holes = cable.iter().filter(|l| l.is_nan()).count();
        let (mut gaps, mut missing, mut longest, mut now) = (0, 0, 0, 0);
        for (ms, level) in cable.iter().chain([&1.0]).enumerate() {
            if *level == 0.0 {
                now += 1;
                continue;
            }
            if now >= GAP {
                gaps += 1;
                missing += now;
                longest = longest.max(now);
                if gaps <= 20 {
                    let at = (ms - now) as f64 / 1000.0 + 1.0;
                    println!("nothing for {now} ms at {at:.2} s");
                }
            }
            now = 0;
        }
        println!("missing sound: {gaps} times, {missing} ms, longest {longest} ms");
        println!("not recorded by this program: {holes} ms");
        if let Some((_, reference)) = reference {
            let reference = std::mem::take(&mut *reference.lock().unwrap());
            let reference = &reference[1000.min(reference.len())..];
            for (i, (early, late)) in reference
                .chunks(10_000)
                .zip(cable.chunks(10_000))
                .enumerate()
            {
                if let Some((ms, alike)) = delay(early, late) {
                    println!("from {} s: {ms} ms later, alike {alike:.2}", i * 10 + 1);
                }
            }
        }
    }
}
