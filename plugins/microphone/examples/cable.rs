//! Plays DeckStudio and a phone to the real plugin, records what comes out of the virtual cable,
//! and says how good it is. Nothing is heard: it refuses to run without a virtual cable.
//!
//! `cargo run --release -p deckstudio-microphone --example cable -- [seconds] [ppm] [late ms]`
//!
//! `ppm` is how much faster the clock of the phone is. With `late`, every few seconds sound comes
//! that much too late and then all at once, as over a bad Wi-Fi.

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
    use std::io::BufReader;
    use std::process::{Command, Stdio};
    use std::sync::mpsc::{Receiver, channel};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use deckstudio_microphone::hurry;
    use deckstudio_plugin::{
        Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
    };
    use serde_json::{Value, json};

    const RATE: f64 = 48_000.0;
    const TONE: f64 = 1000.0;
    const LEVEL: f64 = 0.25;
    /// The tone is off for this long at the start of every period: its return shows the delay.
    const PERIOD: f64 = 5.0;
    const PAUSE: f64 = 0.5;
    /// Before the first tone everything must have started.
    const LEAD: f64 = 3.0;

    /// What was recorded in one block: when its first sample was at the cable, and the samples.
    type Recorded = Arc<Mutex<Vec<(Instant, Vec<f32>)>>>;

    /// The time in the sound to send, and whether there is a tone then.
    fn tone_at(time: f64) -> f64 {
        if time < LEAD || (time - LEAD) % PERIOD >= PERIOD - PAUSE {
            return 0.0;
        }
        LEVEL * (std::f64::consts::TAU * TONE * time).sin()
    }

    fn record() -> Option<(cpal::Stream, u32, Recorded)> {
        let device = cpal::default_host().input_devices().ok()?.find(|d| {
            d.description()
                .is_ok_and(|d| d.name().to_lowercase().starts_with("cable output"))
        })?;
        let config = device.default_input_config().ok()?;
        let (rate, channels) = (config.sample_rate(), usize::from(config.channels()));
        println!("recording {rate} Hz, {channels} channels");
        let recorded = Recorded::default();
        let to = recorded.clone();
        let mut urgent = false;
        // What the clock of the recording said, and when.
        let clock = Arc::new(OnceLock::<(cpal::StreamInstant, Instant)>::new());
        let origin = clock.clone();
        let stream = device
            .build_input_stream(
                config.into(),
                move |block: &[f32], info: &cpal::InputCallbackInfo| {
                    if !std::mem::replace(&mut urgent, true) {
                        hurry();
                    }
                    let Some((zero, then)) = origin.get() else {
                        return;
                    };
                    let since = info.timestamp().capture.checked_duration_since(*zero);
                    let Some(since) = since else {
                        return;
                    };
                    let left = block.iter().step_by(channels).copied().collect();
                    to.lock().unwrap().push((*then + since, left));
                },
                |e| println!("the recording itself has a gap: {e}"),
                None,
            )
            .ok()?;
        let _ = clock.set((stream.now(), Instant::now()));
        stream.play().ok()?;
        Some((stream, rate, recorded))
    }

    pub fn main() {
        let argument = |i, default| {
            let given = std::env::args().nth(i);
            given.map_or(default, |a| a.parse::<f64>().expect("a number"))
        };
        let (seconds, ppm, late) = (argument(1, 30.0), argument(2, 0.0), argument(3, 0.0));
        // If that is the cable, other sounds of the computer are in the recording, too.
        let default = cpal::default_host().default_output_device();
        let default = default.and_then(|d| Some(d.description().ok()?.name().to_owned()));
        println!(
            "Windows plays to: {}",
            default.as_deref().unwrap_or("nothing")
        );
        let Some((stream, rate, recorded)) = record() else {
            println!("There is no “CABLE Output” to record.");
            std::process::exit(1);
        };
        let data = tempfile::tempdir().unwrap();
        let program = std::env::current_exe().unwrap();
        let program = program.ancestors().find_map(|dir| {
            let program = dir.join("deckstudio-microphone.exe");
            program.exists().then_some(program)
        });
        let mut plugin = Command::new(program.expect("build the plugin first"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut to = plugin.stdin.take().unwrap();
        let mut from = BufReader::new(plugin.stdout.take().unwrap());
        let (states, told) = channel::<Value>();
        thread::spawn(move || {
            while let Ok(Some(frame)) = read_frame(&mut from) {
                if let Frame::Message(PluginMessage::State { state }) = frame {
                    let _ = states.send(state);
                }
            }
        });
        write_message(
            &mut to,
            &HostMessage::Hello {
                protocol: PROTOCOL,
                app_version: env!("CARGO_PKG_VERSION").to_owned(),
                data_dir: data.path().to_str().unwrap().to_owned(),
            },
        )
        .unwrap();
        let state = wait_for(&told, |state| !state["outputs"].is_null());
        println!("output: {}", state["output"]);
        assert_eq!(state["output"]["virtual"], true, "no virtual cable");
        write_message(
            &mut to,
            &HostMessage::Open {
                stream: 1,
                device_id: "tone".to_owned(),
                device_name: "Tone".to_owned(),
            },
        )
        .unwrap();
        let format =
            json!({"type":"format","codec":"pcm16","sampleRate":48000,"channels":1,"frameMs":10});
        write_data(&mut to, 1, format!("\0{format}").as_bytes()).unwrap();

        hurry();
        let start = Instant::now();
        // By its own clock the phone records a frame every 10 ms, and sends it when it is full.
        let real = |time: f64| start + Duration::from_secs_f64(time / (1.0 + ppm / 1e6));
        let mut shown = start;
        let mut behind = Duration::ZERO;
        for i in 0..(seconds * 100.0) as u32 {
            let begin = f64::from(i) / 100.0;
            let mut frame = vec![1];
            frame.extend(((begin * 1e6) as u64).to_be_bytes());
            for s in 0..480 {
                let sample = tone_at(begin + f64::from(s) / RATE) * 32767.0;
                frame.extend((sample.round() as i16).to_le_bytes());
            }
            let mut send_at = real(begin + 0.01);
            // Every 7 s, so sometimes within a pause of the tone and mostly not.
            let phase = begin % 7.0;
            if late > 0.0 && begin > LEAD && phase < late / 1000.0 {
                send_at = real(begin - phase + late / 1000.0);
            }
            thread::sleep(send_at.saturating_duration_since(Instant::now()));
            behind = behind.max(send_at.elapsed());
            write_data(&mut to, 1, &frame).unwrap();
            while let Ok(state) = told.try_recv() {
                if !state["error"].is_null() {
                    println!("{:.1} s: {}", start.elapsed().as_secs_f64(), state["error"]);
                }
            }
            if shown.elapsed() > Duration::from_secs(60) {
                shown = Instant::now();
                println!("{:.0} s", start.elapsed().as_secs_f64());
            }
        }
        thread::sleep(Duration::from_millis(500));
        write_message(&mut to, &HostMessage::Shutdown {}).unwrap();
        println!("the plugin ended: {}", plugin.wait().unwrap());
        // More than a few ms is not the fault of the plugin, but of a busy computer.
        println!("this program itself was at most {behind:.0?} late");
        drop(stream);
        let recorded = std::mem::take(&mut *recorded.lock().unwrap());
        report(&recorded, f64::from(rate), start, seconds, ppm);
    }

    fn wait_for(told: &Receiver<Value>, wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            let state = told.recv_timeout(Duration::from_secs(10)).expect("a state");
            if wanted(&state) {
                return state;
            }
        }
    }

    fn report(recorded: &[(Instant, Vec<f32>)], rate: f64, start: Instant, seconds: f64, ppm: f64) {
        let samples: Vec<f64> = recorded
            .iter()
            .flat_map(|(_, s)| s.iter().map(|s| f64::from(*s)))
            .collect();
        // When each sample was at the cable, in seconds after the start of the phone: from the
        // time of its block.
        let mut times = Vec::with_capacity(samples.len());
        for (at, block) in recorded {
            let at = at.saturating_duration_since(start).as_secs_f64()
                - start.saturating_duration_since(*at).as_secs_f64();
            times.extend((0..block.len()).map(|i| at + i as f64 / rate));
        }

        // The level in windows of 5 ms.
        let window = (rate / 200.0) as usize;
        let levels: Vec<f64> = samples
            .chunks(window)
            .map(|w| (2.0 * w.iter().map(|s| s * s).sum::<f64>() / w.len() as f64).sqrt())
            .collect();
        let loud = |w: usize| levels.get(w).is_some_and(|l| *l > LEVEL / 2.0);

        // Every return of the tone.
        let mut delays = Vec::new();
        for i in 0.. {
            let sent = LEAD + f64::from(i) * PERIOD;
            if sent + PERIOD > seconds {
                break;
            }
            let sent = sent / (1.0 + ppm / 1e6);
            let from = times.partition_point(|t| *t < sent);
            let begins = samples[from..].iter().position(|s| s.abs() > LEVEL / 2.0);
            if let Some(begins) = begins {
                delays.push((times[from + begins] - sent) * 1000.0);
            }
        }
        // Where the tone should be steady: away from both of its ends.
        let steady = |time: f64| {
            let time = time * (1.0 + ppm / 1e6);
            let phase = (time - LEAD) % PERIOD;
            time > LEAD && time < seconds - 0.5 && phase > 0.6 && phase < PERIOD - PAUSE - 0.1
        };
        let (mut gaps, mut gap_ms, mut dips, mut heard) = (0, 0.0, 0, Vec::new());
        let mut before = true;
        for (w, level) in levels.iter().enumerate() {
            if !steady(times[w * window]) {
                before = true;
                continue;
            }
            heard.push(*level);
            if !loud(w) {
                gap_ms += 5.0;
                if before {
                    gaps += 1;
                    println!("gap at {:.2} s", times[w * window]);
                }
            } else if (level / LEVEL - 1.0).abs() > 0.03 {
                dips += 1;
            }
            before = loud(w);
        }
        heard.sort_by(f64::total_cmp);

        // The pitch in each period of the tone, from the turn of its phase in steps of 10 ms.
        let mut pitches = Vec::new();
        let step = (rate / 100.0) as usize;
        for second in 0..seconds as usize {
            let from = times.partition_point(|t| *t < second as f64);
            let to = times.partition_point(|t| *t < second as f64 + 1.0);
            if to - from < step * 50 || !steady(times[from]) || !steady(times[to - 1]) {
                continue;
            }
            let phase = |from: usize| {
                let (mut s, mut c) = (0.0, 0.0);
                for (i, x) in samples[from..from + step].iter().enumerate() {
                    let turn = std::f64::consts::TAU * TONE * i as f64 / rate;
                    s += x * turn.cos();
                    c += x * turn.sin();
                }
                f64::atan2(s, c)
            };
            let mut turned = 0.0;
            let count = (to - from) / step - 1;
            for i in 0..count {
                let turn = phase(from + (i + 1) * step) - phase(from + i * step);
                let expected = std::f64::consts::TAU * (TONE * step as f64 / rate).fract();
                let turn = (turn - expected).rem_euclid(std::f64::consts::TAU);
                turned += if turn > std::f64::consts::PI {
                    turn - std::f64::consts::TAU
                } else {
                    turn
                };
            }
            let time = count as f64 * step as f64 / rate;
            pitches.push(TONE + turned / std::f64::consts::TAU / time);
        }

        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let range = |v: &[f64]| {
            let low = v.iter().copied().fold(f64::INFINITY, f64::min);
            (low, v.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        };
        let (low, high) = range(&pitches);
        println!(
            "pitch: {:.3} Hz (each second {low:.3} to {high:.3}), sent {:.3}",
            mean(&pitches),
            TONE * (1.0 + ppm / 1e6)
        );
        println!(
            "level: {:.4} in the middle, sent {LEVEL}; {dips} of {} windows more than 3 % off",
            heard.get(heard.len() / 2).copied().unwrap_or_default(),
            heard.len()
        );
        println!("gaps: {gaps}, {gap_ms} ms together");
        let part = delays.len().div_ceil(6).max(1);
        let (low, high) = range(&delays);
        println!(
            "delay from recording to cable: {:.0} ms ({low:.0} to {high:.0})",
            mean(&delays)
        );
        let course: Vec<String> = delays
            .chunks(part)
            .map(|part| format!("{:.0}", mean(part)))
            .collect();
        println!("delay over time: {} ms", course.join(", "));
    }
}
