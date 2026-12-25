//! Plays DeckStudio with a phone that sends a test picture, for trying the camera without either:
//!
//! ```text
//! cargo run --release -p deckstudio-webcam --example fake_phone -- [seconds] [rotation] [width height]
//! ```
//!
//! Runs `deckstudio-webcam.exe` from the folder above the example, with the driver that is installed.
//! The numbers in the picture are the time it was made; `read_camera` shows how old it is.

#[cfg(windows)]
#[path = "../tests/support/mod.rs"]
mod support;

#[cfg(windows)]
fn main() {
    example::main();
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod example {
    use std::process::{Command, Stdio};
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::{Duration, Instant};

    use deckstudio_plugin::{
        Frame, HostMessage, PROTOCOL, PluginMessage, read_frame, write_data, write_message,
    };

    use crate::support::{Encoder, format, now, picture};

    const FPS: u32 = 30;

    pub fn main() {
        let numbers: Vec<u32> = std::env::args()
            .skip(1)
            .map(|a| a.parse().expect("a number"))
            .collect();
        let get = |at: usize, default| numbers.get(at).copied().unwrap_or(default);
        let (seconds, rotation) = (get(0, 30), get(1, 0));
        let (width, height) = (get(2, 1280), get(3, 720));

        let example = std::env::current_exe().unwrap();
        // …/release/examples/fake_phone.exe
        let folder = example.ancestors().nth(2).unwrap();
        let data = tempfile::tempdir().unwrap();
        let mut plugin = Command::new(folder.join("deckstudio-webcam.exe"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("build the plugin first");
        let mut to = plugin.stdin.take().unwrap();
        let mut from = plugin.stdout.take().unwrap();
        let (asked, key_frames) = channel();
        thread::spawn(move || {
            while let Ok(Some(frame)) = read_frame::<PluginMessage>(&mut from) {
                match frame {
                    Frame::Message(PluginMessage::State { state }) => {
                        println!(
                            "camera {} {}, in use {}, source {}",
                            state["camera"], state["error"], state["inUse"], state["source"]
                        );
                    }
                    Frame::Message(message) => println!("{message:?}"),
                    Frame::Data { bytes, .. } => {
                        println!("to phone: {}", String::from_utf8_lossy(&bytes[1..]));
                        if bytes.ends_with(br#""keyframe"}"#) {
                            let _ = asked.send(());
                        }
                    }
                }
            }
        });
        let hello = HostMessage::Hello {
            protocol: PROTOCOL,
            app_version: "test".to_owned(),
            data_dir: data.path().to_str().unwrap().to_owned(),
        };
        write_message(&mut to, &hello).unwrap();
        let open = HostMessage::Open {
            stream: 1,
            device_id: "fake".to_owned(),
            device_name: "Fake phone".to_owned(),
        };
        write_message(&mut to, &open).unwrap();
        write_data(&mut to, 1, &format(width, height, FPS, rotation)).unwrap();

        let mut encoder = Encoder::new(width, height, FPS, 4_000_000);
        let start = Instant::now();
        for count in 1..=seconds * FPS {
            if key_frames.try_iter().count() > 0 {
                encoder.force_key_frame();
            }
            let message = encoder.message(&picture(width as usize, height as usize, now()));
            write_data(&mut to, 1, &message).unwrap();
            let next = start + Duration::from_secs(1) * count / FPS;
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        let cpu = crate::support::cpu_time(&plugin);
        println!(
            "the plugin used {:.1} % of a processor core",
            100.0 * cpu.as_secs_f64() / start.elapsed().as_secs_f64()
        );
        let end = Instant::now();
        write_message(&mut to, &HostMessage::Shutdown {}).unwrap();
        println!("{}, after {:?}", plugin.wait().unwrap(), end.elapsed());
    }
}
