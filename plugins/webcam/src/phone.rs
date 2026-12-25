//! What a phone and the plugin say to each other on `/plugin/webcam`. The phone is not trusted.

use serde::Deserialize;
use serde_json::json;

use crate::settings::{Facing, Settings};

const JSON: u8 = 0;
const PICTURE: u8 = 1;
/// Before the H.264 of a picture: kind, flags, time.
pub const PICTURE_HEADER: usize = 10;
/// Larger than any picture at the highest bitrate.
const MAX_PICTURE: usize = 2 * 1024 * 1024;
const MAX_JSON: usize = 4096;
const MAX_SIDE: u32 = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Format {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Clockwise, to make it upright.
    pub rotation: u32,
    pub facing: Facing,
}

impl Format {
    fn valid(&self) -> bool {
        self.codec == "h264"
            && (16..=MAX_SIDE).contains(&self.width)
            && (16..=MAX_SIDE).contains(&self.height)
            && matches!(self.rotation, 0 | 90 | 180 | 270)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FromPhone {
    Format(Format),
    /// The H.264 follows after [`PICTURE_HEADER`] bytes.
    Picture {
        key: bool,
    },
}

/// `None` for anything a phone should not send.
pub fn parse(bytes: &[u8]) -> Option<FromPhone> {
    let (kind, rest) = bytes.split_first()?;
    match *kind {
        JSON if rest.len() <= MAX_JSON => {
            #[derive(Deserialize)]
            #[serde(tag = "type", rename_all = "camelCase")]
            enum Message {
                Format(Format),
            }
            let Message::Format(format) = serde_json::from_slice(rest).ok()?;
            format.valid().then_some(FromPhone::Format(format))
        }
        PICTURE if bytes.len() > PICTURE_HEADER && bytes.len() <= MAX_PICTURE => {
            Some(FromPhone::Picture {
                key: rest.first()? & 1 != 0,
            })
        }
        _ => None,
    }
}

fn json_message(message: serde_json::Value) -> Vec<u8> {
    let mut bytes = vec![JSON];
    bytes.extend_from_slice(message.to_string().as_bytes());
    bytes
}

/// What the phone should send; `mirror` is done here.
pub fn settings(settings: &Settings) -> Vec<u8> {
    json_message(json!({
        "type": "settings",
        "width": settings.width,
        "height": settings.height,
        "fps": settings.fps,
        "bitrate": settings.bitrate,
        "facing": settings.facing,
    }))
}

pub fn key_frame() -> Vec<u8> {
    json_message(json!({ "type": "keyframe" }))
}

pub fn stop() -> Vec<u8> {
    json_message(json!({ "type": "stop" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(change: impl FnOnce(&mut serde_json::Value)) -> Option<FromPhone> {
        let mut message = json!({
            "type": "format", "codec": "h264", "width": 1280, "height": 720,
            "fps": 30, "rotation": 90, "facing": "front",
        });
        change(&mut message);
        parse(&json_message(message))
    }

    #[test]
    fn reads_formats() {
        let expected = Format {
            codec: "h264".to_owned(),
            width: 1280,
            height: 720,
            fps: 30,
            rotation: 90,
            facing: Facing::Front,
        };
        assert_eq!(format(|_| {}), Some(FromPhone::Format(expected)));
        assert_eq!(format(|m| m["codec"] = "hevc".into()), None);
        assert_eq!(format(|m| m["rotation"] = 45.into()), None);
        assert_eq!(format(|m| m["width"] = 100_000.into()), None);
        assert_eq!(format(|m| m["height"] = (-1).into()), None);
    }

    #[test]
    fn reads_pictures() {
        let picture = |flags, len| {
            let mut bytes = vec![0; len];
            bytes[0] = PICTURE;
            bytes[1] = flags;
            parse(&bytes)
        };
        assert_eq!(picture(1, 20), Some(FromPhone::Picture { key: true }));
        assert_eq!(picture(0, 20), Some(FromPhone::Picture { key: false }));
        assert_eq!(picture(1, PICTURE_HEADER), None);
        assert_eq!(picture(1, MAX_PICTURE + 1), None);
    }

    #[test]
    fn ignores_garbage() {
        for garbage in [&[][..], &[0], &[1], &[2, 3, 4], b"\0{}", b"\0\xff\xfe"] {
            assert_eq!(parse(garbage), None, "{garbage:?}");
        }
    }

    #[test]
    fn asks_as_the_contract_says() {
        let text = |bytes: Vec<u8>| {
            assert_eq!(bytes[0], JSON);
            serde_json::from_slice::<serde_json::Value>(&bytes[1..]).unwrap()
        };
        assert_eq!(
            text(settings(&Settings::default())),
            json!({"type":"settings","width":1280,"height":720,"fps":30,"bitrate":4_000_000,"facing":"back"})
        );
        assert_eq!(text(key_frame()), json!({"type":"keyframe"}));
        assert_eq!(text(stop()), json!({"type":"stop"}));
    }
}
