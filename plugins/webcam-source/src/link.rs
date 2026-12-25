//! What the media source and the plugin say to each other over a named pipe.
//!
//! The plugin serves the pipe, open to its own user and to Local Service only. The source sends the
//! secret of its [`Key`], then one [`Request`] at a time; each is answered by a status byte, followed
//! by the picture when it is [`PICTURE`]. A picture is sent only when asked for, so none can queue up.

/// The class the DLL registers.
pub const CLASS_ID: u128 = 0x7c0f7a52_52f5_4b0e_9d3b_3a1d6e2f8c41;
/// The attribute of the virtual camera that carries the [`Key`] from the plugin to the source.
pub const KEY_ATTRIBUTE: u128 = 0x2f6b1a0e_6d0c_4f0b_8a57_c1f2f4a9d6b3;

/// NV12 sizes the camera offers, the preferred one first.
pub const SIZES: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (640, 480), (640, 360)];
/// Pictures per second the camera offers.
pub const FPS: u32 = 30;

/// What the source may do with the pipe, as Windows access rights: read, write and wait, but not
/// create a pipe of the same name (which the usual right to write includes).
pub const PIPE_ACCESS: u32 = 0x0012_019b;

/// There is nothing to show.
pub const NOTHING: u8 = 0;
/// Nothing new since the last picture on this pipe.
pub const UNCHANGED: u8 = 1;
/// The picture follows: [`picture_len`] bytes.
pub const PICTURE: u8 = 2;

const HALF: usize = 32;

/// Names the pipe and proves to the plugin that the caller has its camera. Pipe names can be listed
/// by everyone, so the name alone must not be enough to see the picture.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// `None` unless `text` is 64 lowercase hex digits. Any program can create a camera with this
    /// class: nothing else may end up in the path that Local Service opens.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (text.len() == 2 * HALF && text.bytes().all(hex)).then(|| Self(text.to_owned()))
    }

    pub fn from_bytes(random: [u8; HALF]) -> Self {
        Self(random.iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn pipe_name(&self) -> String {
        format!(r"\\.\pipe\DeckStudio.Webcam.{}", &self.0[..HALF])
    }

    /// The first bytes on the pipe.
    pub fn secret(&self) -> [u8; HALF] {
        let mut secret = [0; HALF];
        secret.copy_from_slice(&self.0.as_bytes()[HALF..]);
        secret
    }
}

/// "The newest picture I have not had, in this size."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub width: u32,
    pub height: u32,
}

impl Request {
    pub const LEN: usize = 8;

    pub fn to_bytes(self) -> [u8; Self::LEN] {
        let mut bytes = [0; Self::LEN];
        bytes[..4].copy_from_slice(&self.width.to_le_bytes());
        bytes[4..].copy_from_slice(&self.height.to_le_bytes());
        bytes
    }

    /// `None` when the size is not one the camera offers.
    pub fn from_bytes(bytes: [u8; Self::LEN]) -> Option<Self> {
        let [a, b, c, d, e, f, g, h] = bytes;
        let width = u32::from_le_bytes([a, b, c, d]);
        let height = u32::from_le_bytes([e, f, g, h]);
        SIZES
            .contains(&(width, height))
            .then_some(Self { width, height })
    }
}

/// Bytes of an NV12 picture whose rows are not padded.
pub const fn picture_len(width: u32, height: u32) -> usize {
    width as usize * height as usize * 3 / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_hex_only() {
        let key = Key::from_bytes([0xa7; 32]);
        assert!(Key::parse(key.as_str()).as_ref() == Some(&key));
        assert_eq!(
            key.pipe_name(),
            format!(r"\\.\pipe\DeckStudio.Webcam.{}", "a7".repeat(16))
        );
        assert_eq!(
            key.secret(),
            *"a7".repeat(16).as_bytes().first_chunk().unwrap()
        );
        for bad in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "A".repeat(64),
            format!(r"..\{}", "a".repeat(61)),
            "é".repeat(32),
        ] {
            assert!(Key::parse(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn requests_ask_for_offered_sizes_only() {
        for (width, height) in SIZES {
            let request = Request { width, height };
            assert_eq!(Request::from_bytes(request.to_bytes()), Some(request));
        }
        let huge = Request {
            width: u32::MAX,
            height: 2,
        };
        assert_eq!(Request::from_bytes(huge.to_bytes()), None);
        assert_eq!(picture_len(1280, 720), 1_382_400);
    }
}
