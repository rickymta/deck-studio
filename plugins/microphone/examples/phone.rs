//! Runs the real plugin as DeckStudio does, and is a phone that sends a tone of 440 Hz.
//!
//! `cargo run --release -p deckstudio-microphone --example phone -- <program> [seconds]`

use std::error::Error;
use std::io::BufReader;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use deckstudio_microphone::RATE;
use deckstudio_plugin::{
    Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
};

const SAMPLES: usize = RATE as usize / 100;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let program = args.next().ok_or("the program of the plugin is missing")?;
    let seconds: u64 = args.next().map_or(Ok(10), |s| s.parse())?;
    let data = std::env::temp_dir().join("deckstudio-microphone-example");
    std::fs::create_dir_all(&data)?;

    let mut plugin = Command::new(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut to = plugin.stdin.take().ok_or("no stdin")?;
    let mut from = BufReader::new(plugin.stdout.take().ok_or("no stdout")?);
    thread::spawn(move || {
        while let Ok(Some(frame)) = read_frame::<PluginMessage>(&mut from) {
            if let Frame::Message(PluginMessage::State { mut state }) = frame {
                // It changes ten times a second.
                state.as_object_mut().map(|s| s.remove("level"));
                println!("{state}");
            }
        }
    });

    write_message(
        &mut to,
        &HostMessage::Hello {
            protocol: PROTOCOL,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            data_dir: data.to_string_lossy().into_owned(),
        },
    )?;
    write_message(
        &mut to,
        &HostMessage::Open {
            stream: 1,
            device_id: "example".to_owned(),
            device_name: "Example".to_owned(),
        },
    )?;
    let format =
        br#"{"type":"format","codec":"pcm16","sampleRate":48000,"channels":1,"frameMs":10}"#;
    write_data(&mut to, 1, &[&[0], &format[..]].concat())?;
    let start = Instant::now();
    for block in 0..seconds * 100 {
        let first = block as usize * SAMPLES;
        let mut bytes = vec![1];
        bytes.extend((first as u64 * 1_000_000 / u64::from(RATE)).to_be_bytes());
        for at in first..first + SAMPLES {
            // Whole periods in a second.
            let turn = (at * 440 % RATE as usize) as f32 / RATE as f32;
            let sample = 0.25 * (turn * std::f32::consts::TAU).sin();
            bytes.extend(((sample * 32768.0) as i16).to_le_bytes());
        }
        write_data(&mut to, 1, &bytes)?;
        let next = start + Duration::from_millis(10) * (block as u32 + 1);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    write_message(&mut to, &HostMessage::Shutdown {})?;
    plugin.wait()?;
    Ok(())
}
