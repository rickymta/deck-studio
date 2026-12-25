//! Turns, mirrors and scales NV12 pictures.

use std::borrow::Cow;

const BLACK: u8 = 16;
const NO_COLOR: u8 = 128;

pub struct Picture {
    /// NV12 without padding, `width` × `height`.
    pub nv12: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// The part that shows the picture: H.264 codes multiples of 16. Even numbers.
    pub visible: Area,
    /// Clockwise, to make it upright: 0, 90, 180 or 270.
    pub rotation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

impl Area {
    pub fn fits(&self, width: usize, height: usize) -> bool {
        let even = [self.left, self.top, self.width, self.height]
            .iter()
            .all(|n| n.is_multiple_of(2));
        let inside = |from: usize, len: usize, all| from.checked_add(len).is_some_and(|e| e <= all);
        even && self.width > 0
            && self.height > 0
            && inside(self.left, self.width, width)
            && inside(self.top, self.height, height)
    }
}

impl Picture {
    #[cfg(test)]
    pub fn gray(width: usize, height: usize) -> Self {
        Self {
            nv12: vec![NO_COLOR; width * height * 3 / 2],
            width,
            height,
            visible: Area {
                left: 0,
                top: 0,
                width,
                height,
            },
            rotation: 0,
        }
    }

    /// Draws it upright into the NV12 picture `out`, as large as fits, with black around it.
    /// `width` and `height` are even and `out` has their size.
    pub fn draw(&self, mirror: bool, width: usize, height: usize, out: &mut [u8]) {
        let sideways = matches!(self.rotation, 90 | 270);
        let (across, down) = if sideways {
            (self.visible.height, self.visible.width)
        } else {
            (self.visible.width, self.visible.height)
        };
        // The larger of the two that still fits, in even numbers.
        let (w, h) = if across * height > width * down {
            (width, (width * down / across).max(2) & !1)
        } else {
            ((height * across / down).max(2) & !1, height)
        };
        let (left, top) = (((width - w) / 2) & !1, ((height - h) / 2) & !1);
        let (luma, chroma) = out.split_at_mut(width * height);
        if (w, h) != (width, height) {
            luma.fill(BLACK);
            chroma.fill(NO_COLOR);
        }
        let (from_luma, from_chroma) = self.nv12.split_at(self.width * self.height);
        let area = self.visible;
        let plan = |half: usize| Plan {
            across: steps(across / half, w / half, mirror),
            down: steps(down / half, h / half, false),
        };
        let half = Area {
            left: area.left / 2,
            top: area.top / 2,
            width: area.width / 2,
            height: area.height / 2,
        };
        let from = upright::<1>(from_luma, self.width, area, self.rotation);
        plan(1).draw::<1>(&from, luma, width, left, top);
        let from = upright::<2>(from_chroma, self.width / 2, half, self.rotation);
        plan(2).draw::<2>(&from, chroma, width / 2, left / 2, top / 2);
    }
}

/// Pixels of a plane, `N` bytes each, that is not turned any more.
struct Upright<'a, const N: usize> {
    pixels: Cow<'a, [[u8; N]]>,
    /// From one row to the next.
    row: usize,
    start: usize,
    width: usize,
}

impl<const N: usize> Upright<'_, N> {
    fn row(&self, y: usize) -> &[[u8; N]] {
        &self.pixels[self.start + y * self.row..][..self.width]
    }
}

/// The `area` of a plane with `row` pixels in a row, turned clockwise.
fn upright<const N: usize>(from: &[u8], row: usize, area: Area, rotation: u32) -> Upright<'_, N> {
    let (from, _) = from.as_chunks::<N>();
    let start = area.top * row + area.left;
    if rotation == 0 {
        return Upright {
            pixels: Cow::Borrowed(from),
            row,
            start,
            width: area.width,
        };
    }
    let (w, h) = (area.width, area.height);
    let width = if rotation == 180 { w } else { h };
    let mut pixels = vec![[0; N]; w * h];
    let from_row = |y: usize| &from[start + y * row..][..w];
    if rotation == 180 {
        for (y, to) in pixels.chunks_exact_mut(w).enumerate() {
            for (to, from) in to.iter_mut().zip(from_row(h - 1 - y).iter().rev()) {
                *to = *from;
            }
        }
    } else {
        // Rows become columns. In strips, or every pixel would be a cache miss.
        const STRIP: usize = 16;
        for top in (0..h).step_by(STRIP) {
            let strip = STRIP.min(h - top);
            let rows: [&[[u8; N]]; STRIP] = std::array::from_fn(|i| from_row((top + i).min(h - 1)));
            for (y, to) in pixels.chunks_exact_mut(width).enumerate() {
                if rotation == 90 {
                    let to = &mut to[h - top - strip..][..strip];
                    for (to, from) in to.iter_mut().rev().zip(rows) {
                        *to = from[y];
                    }
                } else {
                    for (to, from) in to[top..][..strip].iter_mut().zip(rows) {
                        *to = from[w - 1 - y];
                    }
                }
            }
        }
    }
    Upright {
        pixels: Cow::Owned(pixels),
        row: width,
        start: 0,
        width,
    }
}

/// Between which two pixels of the source one of the result lies, and how near to the second, of 256.
#[derive(Clone, Copy)]
struct Step {
    first: usize,
    second: usize,
    share: u32,
}

/// For `count` pixels made from `len` pixels.
fn steps(len: usize, count: usize, back: bool) -> Vec<Step> {
    let last = len - 1;
    let place = |at: usize| if back { last - at } else { at };
    (0..count)
        .map(|i| {
            // The middle of the pixel, in 1/256.
            let at = ((2 * i + 1) * len * 128 / count).saturating_sub(128);
            let first = (at / 256).min(last);
            Step {
                first: place(first),
                second: place((first + 1).min(last)),
                share: (at % 256) as u32,
            }
        })
        .collect()
}

struct Plan {
    across: Vec<Step>,
    down: Vec<Step>,
}

impl Plan {
    /// `to_row` pixels in a row of `to`.
    fn draw<const N: usize>(
        &self,
        from: &Upright<N>,
        to: &mut [u8],
        to_row: usize,
        left: usize,
        top: usize,
    ) {
        let (to, _) = to.as_chunks_mut::<N>();
        let same_width = self.across.len() == from.width;
        let back = self.across[0].first != 0;
        let rows = to.chunks_exact_mut(to_row).skip(top);
        for (row, down) in rows.zip(&self.down) {
            let row = &mut row[left..left + self.across.len()];
            let (one, two) = (from.row(down.first), from.row(down.second));
            if same_width && down.share == 0 {
                if back {
                    for (to, from) in row.iter_mut().zip(one.iter().rev()) {
                        *to = *from;
                    }
                } else {
                    row.copy_from_slice(one);
                }
                continue;
            }
            for (pixel, step) in row.iter_mut().zip(&self.across) {
                *pixel = mix(
                    mix(one[step.first], one[step.second], step.share),
                    mix(two[step.first], two[step.second], step.share),
                    down.share,
                );
            }
        }
    }
}

#[inline(always)]
fn mix<const N: usize>(one: [u8; N], two: [u8; N], share: u32) -> [u8; N] {
    std::array::from_fn(|i| {
        ((u32::from(one[i]) * (256 - share) + u32::from(two[i]) * share + 128) >> 8) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4×2, bright pixels numbered, with one colour per 2×2.
    fn small(rotation: u32) -> Picture {
        Picture {
            nv12: vec![1, 2, 3, 4, 5, 6, 7, 8, 100, 200, 110, 210],
            width: 4,
            height: 2,
            visible: Area {
                left: 0,
                top: 0,
                width: 4,
                height: 2,
            },
            rotation,
        }
    }

    fn draw(picture: &Picture, mirror: bool, width: usize, height: usize) -> Vec<u8> {
        let mut out = vec![0; width * height * 3 / 2];
        picture.draw(mirror, width, height, &mut out);
        out
    }

    #[test]
    fn turns_clockwise_and_mirrors_what_is_seen() {
        let out = |turn, mirror| {
            let (w, h) = if turn % 180 == 0 { (4, 2) } else { (2, 4) };
            draw(&small(turn), mirror, w, h)
        };
        assert_eq!(out(0, false), small(0).nv12);
        assert_eq!(out(0, true), [4, 3, 2, 1, 8, 7, 6, 5, 110, 210, 100, 200]);
        assert_eq!(out(90, false), [5, 1, 6, 2, 7, 3, 8, 4, 100, 200, 110, 210]);
        assert_eq!(out(90, true), [1, 5, 2, 6, 3, 7, 4, 8, 100, 200, 110, 210]);
        assert_eq!(
            out(180, false),
            [8, 7, 6, 5, 4, 3, 2, 1, 110, 210, 100, 200]
        );
        assert_eq!(out(180, true), [5, 6, 7, 8, 1, 2, 3, 4, 100, 200, 110, 210]);
        assert_eq!(
            out(270, false),
            [4, 8, 3, 7, 2, 6, 1, 5, 110, 210, 100, 200]
        );
        assert_eq!(out(270, true), [8, 4, 7, 3, 6, 2, 5, 1, 110, 210, 100, 200]);
    }

    #[test]
    fn puts_an_upright_phone_in_the_middle() {
        let mut picture = Picture::gray(1280, 720);
        picture.rotation = 90;
        let out = draw(&picture, false, 1280, 720);
        let row = &out[360 * 1280..][..1280];
        let shown = row.iter().filter(|y| **y == 128).count();
        assert_eq!(shown, 404);
        assert_eq!((row[437], row[438], row[841], row[842]), (16, 128, 128, 16));
        assert!(out[1280 * 720..].iter().all(|c| *c == 128));
    }

    #[test]
    fn shows_the_visible_part_only() {
        let mut picture = Picture::gray(1920, 1088);
        picture.nv12[1920 * 1080..1920 * 1088].fill(255);
        picture.visible.height = 1080;
        assert!(picture.visible.fits(1920, 1088));
        let out = draw(&picture, false, 1920, 1080);
        assert!(out.iter().all(|b| *b == 128));
        // Smaller and larger, no edge comes in either.
        for (width, height) in [(1280, 720), (640, 480), (640, 360)] {
            assert!(!draw(&picture, true, width, height).contains(&255));
        }
        picture.visible.height = 1090;
        assert!(!picture.visible.fits(1920, 1088));
    }

    #[test]
    fn scales_smoothly() {
        let mut picture = Picture::gray(256, 16);
        for (at, y) in picture.nv12[..256 * 16].iter_mut().enumerate() {
            *y = (at % 256) as u8;
        }
        let out = draw(&picture, false, 512, 32);
        let row = &out[..512];
        assert!(row.windows(2).all(|p| p[0] <= p[1] && p[1] - p[0] <= 1));
        let half = draw(&picture, false, 128, 8);
        assert!((0..128).all(|x| half[x].abs_diff((2 * x) as u8) <= 1));
    }

    #[test]
    fn any_size_and_turn_works() {
        for rotation in [0, 90, 180, 270] {
            for (width, height) in [(16, 16), (18, 4000), (4000, 18), (176, 144)] {
                let mut picture = Picture::gray(width, height);
                picture.rotation = rotation;
                draw(&picture, true, 640, 360);
            }
        }
    }
}
