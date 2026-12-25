//! What a phone and the plugin say to each other on `/plugin/microphone`. The phone is not trusted.

use serde::Deserialize;
use serde_json::json;

use crate::{MS, RATE};

const JSON: u8 = 0;
const SOUND: u8 = 1;
/// Before the samples: kind, time.
const SOUND_HEADER: usize = 9;
/// Ten times what a phone sends at once.
const MAX_SAMPLES: usize = 100 * MS;
const MAX_JSON: usize = 4096;

#[derive(Debug, PartialEq)]
pub enum FromPhone {
    /// Whether this version can play what follows.
    Format { known: bool },
    Sound {
        /// When the phone recorded the first sample, in µs by its own clock.
        at: u64,
        samples: Vec<f32>,
    },
}

/// `None` for anything a phone should not send.
pub fn parse(bytes: &[u8]) -> Option<FromPhone> {
    match *bytes.first()? {
        JSON if bytes.len() <= MAX_JSON => {
            #[derive(Deserialize)]
            #[serde(tag = "type", rename_all = "camelCase")]
            enum Message {
                #[serde(rename_all = "camelCase")]
                Format {
                    codec: String,
                    sample_rate: u32,
                    channels: u32,
                },
            }
            let Message::Format {
                codec,
                sample_rate,
                channels,
            } = serde_json::from_slice(&bytes[1..]).ok()?;
            let known = codec == "pcm16" && sample_rate == RATE && channels == 1;
            Some(FromPhone::Format { known })
        }
        SOUND => {
            let (header, samples) = bytes.split_at_checked(SOUND_HEADER)?;
            let (samples, rest) = samples.as_chunks::<2>();
            if !rest.is_empty() || samples.is_empty() || samples.len() > MAX_SAMPLES {
                return None;
            }
            let sample = |s: &[u8; 2]| f32::from(i16::from_le_bytes(*s)) / 32768.0;
            Some(FromPhone::Sound {
                at: u64::from_be_bytes(header[1..].try_into().ok()?),
                samples: samples.iter().map(sample).collect(),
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

/// How the phone should record; gain and mute are done here.
pub fn settings(noise_suppression: bool) -> Vec<u8> {
    json_message(json!({ "type": "settings", "noiseSuppression": noise_suppression }))
}

pub fn stop() -> Vec<u8> {
    json_message(json!({ "type": "stop" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(change: impl FnOnce(&mut serde_json::Value)) -> Option<FromPhone> {
        let mut message = json!({
            "type": "format", "codec": "pcm16", "sampleRate": 48000, "channels": 1, "frameMs": 10,
        });
        change(&mut message);
        parse(&json_message(message))
    }

    #[test]
    fn reads_formats() {
        let is = |known| Some(FromPhone::Format { known });
        assert_eq!(format(|_| {}), is(true));
        assert_eq!(format(|m| m["codec"] = "opus".into()), is(false));
        assert_eq!(format(|m| m["sampleRate"] = 44100.into()), is(false));
        assert_eq!(format(|m| m["channels"] = 2.into()), is(false));
        assert_eq!(format(|m| m["channels"] = (-1).into()), None);
    }

    #[test]
    fn reads_sound() {
        let sound = |samples: &[u8]| {
            let mut bytes = vec![SOUND, 0, 0, 0, 0, 0, 0, 0, 1];
            bytes.extend(samples);
            parse(&bytes)
        };
        assert_eq!(
            sound(&[0, 0x80, 0, 0x40, 0xff, 0xff]),
            Some(FromPhone::Sound {
                at: 1,
                samples: vec![-1.0, 0.5, -1.0 / 32768.0]
            })
        );
        assert_eq!(sound(&[]), None);
        assert_eq!(sound(&[1, 2, 3]), None);
        assert!(sound(&vec![0; 2 * MAX_SAMPLES]).is_some());
        assert_eq!(sound(&vec![0; 2 * MAX_SAMPLES + 2]), None);
    }

    #[test]
    fn ignores_garbage() {
        let long = vec![JSON; MAX_JSON + 1];
        for garbage in [
            &[][..],
            &[0],
            &[1],
            &[1, 2, 3],
            &[2, 3, 4],
            b"\0{}",
            b"\0\xff",
            &long,
        ] {
            assert_eq!(parse(garbage), None, "{garbage:?}");
        }
    }

    #[test]
    fn asks_as_the_contract_says() {
        assert_eq!(
            settings(true),
            b"\0{\"noiseSuppression\":true,\"type\":\"settings\"}"
        );
        assert_eq!(stop(), b"\0{\"type\":\"stop\"}");
    }
}
