//! The picture the camera shows while no phone sends one.

use crate::link::picture_len;

/// Icon and text, 4 bits of brightness per pixel, high half first. `assets/make-waiting.ps1` draws it.
static MASK: &[u8] = include_bytes!("../assets/waiting.bin");
const MASK_WIDTH: usize = 640;
const MASK_HEIGHT: usize = 240;

const BACKGROUND: usize = 30;
const FOREGROUND: usize = 215;

/// NV12 without padding. Both sides must be even.
pub fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![128; picture_len(width, height)];
    let (width, height) = (width as usize, height as usize);
    let (luma, _) = out.split_at_mut(width * height);
    luma.fill(BACKGROUND as u8);
    // As large as fits two thirds of the picture.
    let shown = (width * 2 / 3).min(height * 2 / 3 * MASK_WIDTH / MASK_HEIGHT);
    if shown == 0 {
        return out;
    }
    let shown_height = shown * MASK_HEIGHT / MASK_WIDTH;
    let (left, top) = ((width - shown) / 2, (height - shown_height) / 2);
    let rows = luma.chunks_exact_mut(width).skip(top).take(shown_height);
    for (y, row) in rows.enumerate() {
        for (x, pixel) in row.iter_mut().skip(left).take(shown).enumerate() {
            let light = brightness(x, y, shown);
            *pixel = (BACKGROUND + (FOREGROUND - BACKGROUND) * light / FULL) as u8;
        }
    }
    out
}

/// What [`brightness`] returns for white.
const FULL: usize = 15 * 256 * 256;

/// The mask scaled to a width of `shown`, between its four nearest pixels.
fn brightness(x: usize, y: usize, shown: usize) -> usize {
    let (sx, sy) = (x * MASK_WIDTH * 256 / shown, y * MASK_WIDTH * 256 / shown);
    let (fx, fy) = (sx % 256, sy % 256);
    let (sx, sy) = (sx / 256, sy / 256);
    let top = mask(sx, sy) * (256 - fx) + mask(sx + 1, sy) * fx;
    let bottom = mask(sx, sy + 1) * (256 - fx) + mask(sx + 1, sy + 1) * fx;
    top * (256 - fy) + bottom * fy
}

fn mask(x: usize, y: usize) -> usize {
    let (x, y) = (x.min(MASK_WIDTH - 1), y.min(MASK_HEIGHT - 1));
    let at = y * MASK_WIDTH + x;
    // Never out of range, but a panic here would take the service of every camera down.
    let pair = MASK.get(at / 2).copied().unwrap_or(0);
    usize::from(if at.is_multiple_of(2) {
        pair >> 4
    } else {
        pair & 15
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::SIZES;

    #[test]
    fn has_text_on_a_dark_background_in_every_size() {
        assert_eq!(MASK.len(), MASK_WIDTH * MASK_HEIGHT / 2);
        for (width, height) in SIZES {
            let picture = picture(width, height);
            assert_eq!(picture.len(), picture_len(width, height));
            let (luma, chroma) = picture.split_at((width * height) as usize);
            assert_eq!(usize::from(luma[0]), BACKGROUND);
            let bright = luma.iter().filter(|y| usize::from(**y) > 190).count();
            assert!(bright > luma.len() / 200, "{width}×{height}: {bright}");
            assert!(chroma.iter().all(|c| *c == 128));
        }
        assert_eq!(picture(2, 2).len(), 6);
    }
}
