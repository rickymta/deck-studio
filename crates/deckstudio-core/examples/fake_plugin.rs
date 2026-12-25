//! Test helper for `tests/plugin_*.rs`: a tiny plugin. What it does wrong is in the file `mode` in
//! its folder; the methods of its `call`s are below. Never used by the app.

use std::io::{Write, stdin, stdout};
use std::path::Path;
use std::time::Duration;

use deckstudio_plugin::{Frame, HostMessage, PluginMessage, read_frame, write_data, write_message};
use serde_json::{Value, json};

fn hang() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn say(message: &PluginMessage) {
    write_message(&mut stdout().lock(), message).expect("the host reads");
}

/// `--install` and `--uninstall` are written down next to the folder of the plugin.
fn setup(step: &str) {
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("../setup.log")
        .expect("a log");
    writeln!(log, "{step}").expect("written");
    if Path::new("setup-fails").exists() {
        std::process::exit(1);
    }
}

fn main() {
    if let Some(step) = std::env::args().nth(1) {
        return setup(&step);
    }
    let mode = std::fs::read_to_string("mode").unwrap_or_default();
    match mode.trim() {
        "crash" => std::process::exit(3),
        "silent" => hang(),
        _ => {}
    }
    let mut from = stdin().lock();
    let Ok(Some(Frame::Message(HostMessage::Hello {
        protocol,
        app_version,
        data_dir,
    }))) = read_frame(&mut from)
    else {
        panic!("hello comes first");
    };
    eprintln!("fake plugin started");
    say(&PluginMessage::Ready {});
    if mode.trim() == "hang" {
        hang();
    }
    let hello = json!({"protocol": protocol, "appVersion": app_version, "dataDir": data_dir});
    let mut phones: Vec<Value> = Vec::new();
    while let Ok(Some(frame)) = read_frame(&mut from) {
        let message = match frame {
            // Phone data comes back with a `!` in front.
            Frame::Data { stream, bytes } => {
                let back = [b"!", &bytes[..]].concat();
                write_data(&mut stdout().lock(), stream, &back).expect("the host reads");
                continue;
            }
            Frame::Message(message) => message,
        };
        match message {
            HostMessage::Shutdown {} => break,
            HostMessage::Open {
                stream,
                device_id,
                device_name,
            } => {
                phones.push(json!({"stream": stream, "id": device_id, "name": device_name}));
                say(&PluginMessage::State {
                    state: json!({ "phones": phones }),
                });
            }
            HostMessage::Close { stream } => {
                phones.retain(|p| p["stream"] != stream);
                say(&PluginMessage::State {
                    state: json!({ "phones": phones }),
                });
            }
            HostMessage::Call { id, method, params } => {
                let (result, error) = match method.as_str() {
                    "echo" => (params, None),
                    "hello" => (hello.clone(), None),
                    "fail" => (Value::Null, Some("No camera.".to_owned())),
                    "silence" => continue,
                    "crash" => std::process::exit(3),
                    "hang" => hang(),
                    "garbage" => {
                        println!("this is not a frame, and it is long enough to look like one");
                        continue;
                    }
                    "state" => {
                        say(&PluginMessage::State { state: params });
                        (Value::Null, None)
                    }
                    "tell" => {
                        say(&PluginMessage::Tell {
                            device_id: params["deviceId"].as_str().unwrap_or_default().to_owned(),
                            data: params["data"].clone(),
                        });
                        (Value::Null, None)
                    }
                    "close" => {
                        let stream = params["stream"].as_u64().unwrap_or_default() as u32;
                        phones.retain(|p| p["stream"] != stream);
                        say(&PluginMessage::Close { stream });
                        (Value::Null, None)
                    }
                    other => (Value::Null, Some(format!("no method {other}"))),
                };
                say(&PluginMessage::Reply { id, result, error });
            }
            HostMessage::Hello { .. } => {}
        }
    }
    // Seen by the tests: it ended by itself instead of being killed.
    let _ = std::fs::write("ended", "");
}
