//! What DeckStudio (the host) and a plugin process say to each other over the plugin's stdin and
//! stdout. The plugin's stderr goes to the log. See `protocol/PLUGINS.md`.
//!
//! A frame is `length: u32 LE` (of what follows), `kind: u8`, then either a JSON message (kind 0)
//! or `stream: u32 LE` and raw bytes to or from a phone (kind 1).

#[cfg(windows)]
pub mod win_setup;

use std::io::{self, ErrorKind, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Version of this protocol; `Hello` and the manifest carry it.
pub const PROTOCOL: u32 = 1;
/// Longest frame, without its length field.
pub const MAX_FRAME: usize = 4 * 1024 * 1024;

const JSON: u8 = 0;
const DATA: u8 = 1;

/// `plugin.json` in the folder of a plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// `[a-z][a-z0-9-]{0,31}`; also the folder name and the last part of `/plugin/<id>`.
    pub id: String,
    pub name: String,
    /// The DeckStudio version it was released with; only that one runs it.
    pub version: String,
    pub protocol: u32,
    /// File name of the program, in the same folder.
    pub program: String,
    /// The host runs `<program> --install` after unpacking and `<program> --uninstall` before
    /// deleting, waits, and takes a non-zero exit code as a failure. A program that needs
    /// administrator rights for this asks for them itself.
    #[serde(default)]
    pub setup: bool,
}

/// Whether `id` can name a plugin. It becomes a folder name: check it before building a path.
pub fn valid_id(id: &str) -> bool {
    id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum HostMessage {
    /// Always first.
    Hello {
        protocol: u32,
        app_version: String,
        /// Where the plugin keeps its settings; exists, and survives updates.
        data_dir: String,
    },
    /// Something the user did in the desktop window. Answered by one `Reply` with the same `id`.
    Call {
        id: u64,
        method: String,
        #[serde(default)]
        params: Value,
    },
    /// A paired phone opened `/plugin/<id>`; its data follows under this number.
    Open {
        stream: u32,
        device_id: String,
        device_name: String,
    },
    /// The phone is gone. Not sent for a stream the plugin closed.
    Close { stream: u32 },
    /// Clean up and exit within 3 s, or be killed. The end of stdin means the same.
    Shutdown {},
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PluginMessage {
    /// The answer to `Hello`, within 10 s.
    Ready {},
    Reply {
        id: u64,
        #[serde(default)]
        result: Value,
        /// Shown to the user; `result` is ignored when set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// What the plugin's page in the desktop window shows. Replaces the one before.
    State { state: Value },
    /// Sent to a connected phone as `pluginMessage` on `/ws`; dropped when it is not connected.
    Tell { device_id: String, data: Value },
    /// Ends the connection of a phone.
    Close { stream: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Frame<M> {
    Message(M),
    /// Bytes from or to the phone behind `stream`.
    Data {
        stream: u32,
        bytes: Vec<u8>,
    },
}

/// Reads one frame; `None` at a clean end. A message of an unknown type is an `InvalidData`
/// error: both sides are always of the same version.
pub fn read_frame<M: DeserializeOwned>(from: &mut impl Read) -> io::Result<Option<Frame<M>>> {
    let mut len = [0; 4];
    match from.read(&mut len[..1]) {
        Ok(0) => return Ok(None),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::Interrupted => return read_frame(from),
        Err(e) => return Err(e),
    }
    from.read_exact(&mut len[1..])?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(invalid(format!("a frame of {len} bytes")));
    }
    let mut kind = [0];
    from.read_exact(&mut kind)?;
    match kind[0] {
        JSON => {
            let mut json = vec![0; len - 1];
            from.read_exact(&mut json)?;
            let message = serde_json::from_slice(&json).map_err(|e| invalid(e.to_string()))?;
            Ok(Some(Frame::Message(message)))
        }
        DATA if len >= 5 => {
            let mut stream = [0; 4];
            from.read_exact(&mut stream)?;
            let mut bytes = vec![0; len - 5];
            from.read_exact(&mut bytes)?;
            let stream = u32::from_le_bytes(stream);
            Ok(Some(Frame::Data { stream, bytes }))
        }
        kind => Err(invalid(format!("a frame of kind {kind} and {len} bytes"))),
    }
}

/// Writes one message and flushes.
pub fn write_message(to: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let json = serde_json::to_vec(message)?;
    write_parts(to, &[&[JSON], &json])
}

/// Writes the bytes for or from the phone behind `stream`, and flushes.
pub fn write_data(to: &mut impl Write, stream: u32, bytes: &[u8]) -> io::Result<()> {
    write_parts(to, &[&[DATA], &stream.to_le_bytes(), bytes])
}

fn write_parts(to: &mut impl Write, parts: &[&[u8]]) -> io::Result<()> {
    let len: usize = parts.iter().map(|p| p.len()).sum();
    if len > MAX_FRAME {
        return Err(invalid(format!("a frame of {len} bytes")));
    }
    to.write_all(&(len as u32).to_le_bytes())?;
    for part in parts {
        to.write_all(part)?;
    }
    to.flush()
}

fn invalid(what: String) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, what)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(bytes: &[u8]) -> io::Result<Option<Frame<HostMessage>>> {
        read_frame(&mut &bytes[..])
    }

    #[test]
    fn frames_come_back_in_order() {
        let open = HostMessage::Open {
            stream: 7,
            device_id: "d".to_owned(),
            device_name: "Pixel".to_owned(),
        };
        let mut wire = Vec::new();
        write_message(&mut wire, &open).unwrap();
        write_data(&mut wire, 7, &[1, 2, 3]).unwrap();
        write_data(&mut wire, 8, &[]).unwrap();
        let mut from = &wire[..];
        let mut next = || read_frame::<HostMessage>(&mut from).unwrap();
        assert_eq!(next(), Some(Frame::Message(open)));
        let data = |stream, bytes: &[u8]| {
            let bytes = bytes.to_vec();
            Some(Frame::Data { stream, bytes })
        };
        assert_eq!(next(), data(7, &[1, 2, 3]));
        assert_eq!(next(), data(8, &[]));
        assert_eq!(next(), None);
    }

    #[test]
    fn bad_frames_are_errors() {
        let mut long = u32::MAX.to_le_bytes().to_vec();
        long.push(JSON);
        for bad in [
            &[0, 0, 0, 0][..],         // empty
            &long,                     // longer than allowed: nothing is allocated for it
            &[9, 0],                   // cut off in the length
            &[9, 0, 0, 0, 1, 1],       // cut off in the frame
            &[2, 0, 0, 0, DATA, 1],    // no room for the stream
            &[1, 0, 0, 0, 9],          // unknown kind
            &[3, 0, 0, 0, JSON, 1, 2], // no JSON
        ] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
        assert!(write_data(&mut Vec::new(), 1, &vec![0; MAX_FRAME]).is_err());
    }

    #[test]
    fn messages_are_camel_case() {
        let json = |m: &dyn erased::Json| m.json();
        assert_eq!(
            json(&HostMessage::Hello {
                protocol: PROTOCOL,
                app_version: "1.2.3".to_owned(),
                data_dir: "/d".to_owned(),
            }),
            json!({"type":"hello","protocol":1,"appVersion":"1.2.3","dataDir":"/d"})
        );
        assert_eq!(json(&HostMessage::Shutdown {}), json!({"type":"shutdown"}));
        assert_eq!(
            json(&PluginMessage::Tell {
                device_id: "d".to_owned(),
                data: json!({"type":"start"}),
            }),
            json!({"type":"tell","deviceId":"d","data":{"type":"start"}})
        );
        let reply: PluginMessage =
            serde_json::from_value(json!({"type":"reply","id":3,"error":"No."})).unwrap();
        let error = Some("No.".to_owned());
        assert_eq!(
            reply,
            PluginMessage::Reply {
                id: 3,
                result: Value::Null,
                error
            }
        );
    }

    mod erased {
        pub trait Json {
            fn json(&self) -> serde_json::Value;
        }
        impl<T: serde::Serialize> Json for T {
            fn json(&self) -> serde_json::Value {
                serde_json::to_value(self).unwrap()
            }
        }
    }

    #[test]
    fn ids_are_safe_folder_names() {
        for good in ["webcam", "phone-audio", "a1"] {
            assert!(valid_id(good), "{good}");
        }
        let long = "a".repeat(33);
        for bad in ["", "..", "a/b", "a\\b", "A", "1a", "-a", "a.b", "é", &long] {
            assert!(!valid_id(bad), "{bad}");
        }
    }
}
