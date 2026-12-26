//! Small pictures for the preview window of DeckStudio.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use serde_json::{Value, json};

use crate::screen::{Next, Screen};
use crate::settings::Settings;

const WIDTH: usize = 640;
const QUALITY: u8 = 80;
/// An unchanged picture is answered after this long.
const WAIT: Duration = Duration::from_millis(500);

/// A call of the window that waits for its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub call: u64,
    /// The number of the picture it has.
    pub seen: Option<u64>,
    /// Even numbers, in the shape that was asked from the phone.
    pub width: usize,
    pub height: usize,
}

impl Request {
    pub fn new(call: u64, params: &Value, settings: &Settings) -> Self {
        let (width, height) = (settings.width as usize, settings.height as usize);
        Self {
            call,
            seen: params["seen"].as_u64(),
            width: WIDTH,
            height: (WIDTH * height / width).max(2) & !1,
        }
    }

    /// The result of the call: see "Webcam" in `protocol/PLUGINS.md`.
    ///
    /// # Errors
    /// A sentence for the user.
    pub fn answer(&self, screen: &Screen) -> Result<Value, String> {
        let mut number = self.seen;
        let image = match screen.next(&mut number, WAIT) {
            Next::Unchanged => return Ok(Value::Null),
            Next::Nothing => None,
            Next::Picture { picture, mirror } => {
                let mut nv12 = vec![0; self.width * self.height * 3 / 2];
                picture.draw(mirror, self.width, self.height, &mut nv12);
                drop(picture);
                let jpeg = jpeg(&nv12, self.width, self.height)
                    .map_err(|e| format!("The preview does not work: {e}"))?;
                Some(STANDARD.encode(jpeg))
            }
        };
        Ok(json!({ "number": number, "image": image }))
    }
}

fn jpeg(nv12: &[u8], width: usize, height: usize) -> image::ImageResult<Vec<u8>> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY).encode(
        &rgb(nv12, width, height),
        width as u32,
        height as u32,
        ExtendedColorType::Rgb8,
    )?;
    Ok(out)
}

/// BT.709 with the limited range, as programs read NV12 of this size from a camera.
fn rgb(nv12: &[u8], width: usize, height: usize) -> Vec<u8> {
    let (luma, chroma) = nv12.split_at(width * height);
    let mut out = Vec::with_capacity(width * height * 3);
    for (y, row) in luma.chunks_exact(width).enumerate() {
        let colors = &chroma[y / 2 * width..][..width];
        for (x, luma) in row.iter().enumerate() {
            let at = x & !1;
            let c = 298 * (i32::from(*luma) - 16) + 128;
            let (u, v) = (i32::from(colors[at]) - 128, i32::from(colors[at + 1]) - 128);
            let byte = |n: i32| (n >> 8).clamp(0, 255) as u8;
            out.extend([
                byte(c + 459 * v),
                byte(c - 55 * u - 136 * v),
                byte(c + 541 * u),
            ]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Picture;

    fn request(seen: Option<u64>) -> Request {
        Request::new(1, &json!({ "seen": seen }), &Settings::default())
    }

    #[test]
    fn has_the_shape_of_the_settings() {
        assert_eq!((request(None).width, request(None).height), (640, 360));
        let settings = Settings {
            width: 640,
            height: 480,
            ..Settings::default()
        };
        assert_eq!(Request::new(1, &Value::Null, &settings).height, 480);
    }

    #[test]
    fn colors() {
        // White, black and red.
        assert_eq!(rgb(&[235, 235, 235, 235, 128, 128], 2, 2), [255; 12]);
        assert_eq!(rgb(&[16, 16, 16, 16, 128, 128], 2, 2), [0; 12]);
        let red = &rgb(&[63, 63, 63, 63, 102, 240], 2, 2)[..3];
        assert!(red[0] > 250 && red[1] < 5 && red[2] < 5, "{red:?}");
    }

    #[test]
    fn answers_each_picture_once() {
        let screen = Screen::default();
        let nothing = request(None).answer(&screen).unwrap();
        assert_eq!(nothing, json!({ "number": 0, "image": null }));
        assert_eq!(request(Some(0)).answer(&screen).unwrap(), Value::Null);

        screen.show(Picture::gray(1280, 720));
        let shown = request(Some(0)).answer(&screen).unwrap();
        assert_eq!(shown["number"], 1);
        let jpeg = STANDARD.decode(shown["image"].as_str().unwrap()).unwrap();
        let picture = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!(picture.dimensions(), (640, 360));
        let pixel = picture.get_pixel(320, 180).0;
        assert!(pixel.iter().all(|c| c.abs_diff(130) < 4), "{pixel:?}");
        assert_eq!(request(Some(1)).answer(&screen).unwrap(), Value::Null);
    }
}
