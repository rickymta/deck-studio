//! Dev tool: cuts the button icons out of the two supplied icon sheets in
//! `assets/icon-sheets/` and writes 128×128 rounded PNGs to `assets/icons/`.
//!
//! Run: `cargo run -p deckstudio-core --example crop_icon_tiles -- <contact-sheet.png>`
//!
//! * `office.webp` → copy, cut, paste, undo, redo, select-all, save, find,
//!   screenshot, lock, desktop, switch-window, tab-new, tab-close, tab-reopen,
//!   zoom-in, zoom-out, browser, mail, calculator, mute, mic-off
//! * `media.webp` → play-pause, prev, next, record, volume-up, volume-down,
//!   volume, stream, scene, eye
//!
//! * `system.webp`, `meeting.webp`, `window.webp`, `dev.webp` → 12 tiles each
//!   (names in `SHEETS` below, row-major)
//!
//! The remaining icons (app, back, camera, camera-off, folder, keyboard, link,
//! mic, page, sound, source, text) are SVG-only and come from
//! `examples/render_icons.rs`.
//!
//! Tiles are found automatically: vivid (saturated) pixels form the tile
//! bodies, while the dark background, soft glow, white labels and the grey
//! sparkle watermark are not vivid enough. Connected components give tight
//! bounding boxes, sorted row-major.

use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage, codecs::png};
use std::path::{Path, PathBuf};

const SIZE: u32 = 128;
/// Minimum `max-min` of RGB for a pixel to count as tile body.
const VIVID: i32 = 60;

struct Sheet {
    file: &'static str,
    count: usize,
    /// Names in row-major order; `""` = duplicate, skipped.
    names: &'static [&'static str],
    /// Retouches that hide the sparkle watermark where it overlaps a tile.
    patches: &'static [Patch],
}

/// Replaces the `w`×`h` box at (`x`, `y`) with the pixels `dy` rows above it
/// (a plain stretch of tile body/edge), feathered at the borders.
struct Patch {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    dy: u32,
}

fn apply_patch(img: &mut RgbaImage, p: &Patch) {
    const FEATHER: f32 = 5.0;
    let src = img.clone();
    for yy in 0..p.h {
        for xx in 0..p.w {
            let edge = (xx.min(p.w - 1 - xx).min(yy).min(p.h - 1 - yy)) as f32;
            let a = ((edge + 0.5) / FEATHER).min(1.0);
            let s = src.get_pixel(p.x + xx, p.y + yy - p.dy).0;
            let d = img.get_pixel_mut(p.x + xx, p.y + yy);
            for c in 0..3 {
                d.0[c] = (s[c] as f32 * a + d.0[c] as f32 * (1.0 - a)).round() as u8;
            }
        }
    }
}

const SHEETS: &[Sheet] = &[
    Sheet {
        file: "office.webp",
        count: 22,
        names: &[
            "copy",
            "cut",
            "paste",
            "undo",
            "redo",
            "select-all",
            "save",
            "find",
            "screenshot",
            "lock",
            "desktop",
            "switch-window",
            "tab-new",
            "tab-close",
            "tab-reopen",
            "zoom-in",
            "zoom-out",
            "browser",
            "mail",
            "calculator",
            "mute",
            "mic-off",
        ],
        patches: &[],
    },
    Sheet {
        file: "media.webp",
        count: 12,
        names: &[
            "play-pause",
            "prev",
            "next",
            "record",
            "volume-up",
            "volume-down",
            "volume",
            "",
            "stream",
            "scene",
            "eye",
            "",
        ],
        patches: &[],
    },
    Sheet {
        file: "system.webp",
        count: 12,
        names: &[
            "cpu",
            "ram",
            "gpu",
            "network",
            "brightness-up",
            "brightness-down",
            "dnd",
            "timer",
            "smart-light",
            "sleep",
            "restart",
            "shutdown",
        ],
        // Sparkle watermark sits on the shutdown tile's right edge.
        patches: &[Patch {
            x: 1008,
            y: 716,
            w: 52,
            h: 56,
            dy: 52,
        }],
    },
    Sheet {
        file: "meeting.webp",
        count: 12,
        names: &[
            "camera-toggle",
            "share-screen",
            "raise-hand",
            "leave-call",
            "push-to-talk",
            "participants",
            "chat",
            "record-meeting",
            "blur-background",
            "reactions",
            "mute-all",
            "schedule-call",
        ],
        // Same watermark on the schedule-call tile (kept clear of the clock).
        patches: &[Patch {
            x: 1014,
            y: 716,
            w: 48,
            h: 56,
            dy: 48,
        }],
    },
    Sheet {
        file: "window.webp",
        count: 12,
        names: &[
            "snap-left",
            "snap-right",
            "maximize",
            "minimize",
            "next-screen",
            "prev-desktop",
            "next-desktop",
            "new-desktop",
            "always-on-top",
            "tile-windows",
            "clean-desktop",
            "lock-aspect",
        ],
        patches: &[],
    },
    Sheet {
        file: "dev.webp",
        count: 12,
        names: &[
            "terminal",
            "git-pull",
            "git-push",
            "git-commit",
            "run-build",
            "debug",
            "stop",
            "inspect-logs",
            "format-code",
            "comment-code",
            "search-files",
            "ai-assistant",
        ],
        patches: &[],
    },
];

#[derive(Clone, Copy)]
struct Bbox {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Bbox {
    fn w(&self) -> u32 {
        self.x1 - self.x0 + 1
    }
    fn h(&self) -> u32 {
        self.y1 - self.y0 + 1
    }
}

fn find_tiles(img: &RgbaImage) -> Vec<Bbox> {
    let (w, h) = img.dimensions();
    let mut mask = vec![false; (w * h) as usize];
    for (x, y, p) in img.enumerate_pixels() {
        let (mx, mn) = p.0[..3].iter().fold((0i32, 255i32), |(a, b), &c| {
            (a.max(c as i32), b.min(c as i32))
        });
        mask[(y * w + x) as usize] = mx - mn >= VIVID && mx >= 150;
    }
    let mut seen = vec![false; mask.len()];
    let mut boxes = Vec::new();
    for sy in 0..h {
        for sx in 0..w {
            let i = (sy * w + sx) as usize;
            if !mask[i] || seen[i] {
                continue;
            }
            let mut b = Bbox {
                x0: sx,
                y0: sy,
                x1: sx,
                y1: sy,
            };
            let mut stack = vec![(sx, sy)];
            seen[i] = true;
            while let Some((x, y)) = stack.pop() {
                b.x0 = b.x0.min(x);
                b.x1 = b.x1.max(x);
                b.y0 = b.y0.min(y);
                b.y1 = b.y1.max(y);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let j = (ny as u32 * w + nx as u32) as usize;
                    if mask[j] && !seen[j] {
                        seen[j] = true;
                        stack.push((nx as u32, ny as u32));
                    }
                }
            }
            if b.w() >= 100 && b.h() >= 100 {
                boxes.push(b);
            }
        }
    }
    // Row-major: group by row (tile centres within half a tile height).
    boxes.sort_by_key(|b| b.y0);
    let mut rows: Vec<Vec<Bbox>> = Vec::new();
    for b in boxes {
        match rows.last_mut() {
            Some(r) if b.y0.abs_diff(r[0].y0) < b.h() / 2 => r.push(b),
            _ => rows.push(vec![b]),
        }
    }
    rows.into_iter()
        .flat_map(|mut r| {
            r.sort_by_key(|b| b.x0);
            r
        })
        .collect()
}

/// Square crop of the tile body, resized to `SIZE`, with an anti-aliased
/// rounded-rectangle alpha mask.
fn make_icon(img: &RgbaImage, b: Bbox) -> RgbaImage {
    let side = b.w().max(b.h());
    let cx = (b.x0 + b.x1 + 1) as f32 / 2.0;
    let cy = (b.y0 + b.y1 + 1) as f32 / 2.0;
    let x0 = (cx - side as f32 / 2.0).round().max(0.0) as u32;
    let y0 = (cy - side as f32 / 2.0).round().max(0.0) as u32;
    let side = side.min(img.width() - x0).min(img.height() - y0);
    let crop = imageops::crop_imm(img, x0, y0, side, side).to_image();
    let mut out = imageops::resize(&crop, SIZE, SIZE, FilterType::Lanczos3);
    let s = SIZE as f32;
    let r = s * 0.22;
    for (x, y, p) in out.enumerate_pixels_mut() {
        // Signed distance to the rounded rect (negative inside), shrunk a hair
        // so the blurred outer edge of the tile never shows.
        let px = (x as f32 + 0.5 - s / 2.0).abs() - (s / 2.0 - r);
        let py = (y as f32 + 0.5 - s / 2.0).abs() - (s / 2.0 - r);
        let d = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - r + INSET;
        let a = (0.5 - d).clamp(0.0, 1.0);
        p.0[3] = (a * 255.0).round() as u8;
    }
    out
}

const INSET: f32 = 0.0;

fn write_png(path: &Path, img: &RgbaImage) {
    let mut buf = Vec::new();
    png::PngEncoder::new_with_quality(
        &mut buf,
        png::CompressionType::Best,
        png::FilterType::Adaptive,
    )
    .write_image(
        img.as_raw(),
        img.width(),
        img.height(),
        ExtendedColorType::Rgba8,
    )
    .expect("encode png");
    assert!(
        buf.len() <= 40 * 1024,
        "{}: {} bytes",
        path.display(),
        buf.len()
    );
    std::fs::write(path, buf).expect("write png");
}

// --- contact sheet -------------------------------------------------------

/// 3×5 glyphs for a–z (rows top→bottom, 3 bits each) and '-'.
const FONT: [[u8; 5]; 27] = [
    [2, 5, 7, 5, 5],
    [6, 5, 6, 5, 6],
    [3, 4, 4, 4, 3],
    [6, 5, 5, 5, 6],
    [7, 4, 6, 4, 7],
    [7, 4, 6, 4, 4],
    [3, 4, 5, 5, 3],
    [5, 5, 7, 5, 5],
    [7, 2, 2, 2, 7],
    [1, 1, 1, 5, 2],
    [5, 5, 6, 5, 5],
    [4, 4, 4, 4, 7],
    [5, 7, 7, 5, 5],
    [6, 5, 5, 5, 5],
    [2, 5, 5, 5, 2],
    [6, 5, 6, 4, 4],
    [2, 5, 5, 7, 1],
    [6, 5, 6, 5, 5],
    [3, 4, 2, 1, 6],
    [7, 2, 2, 2, 2],
    [5, 5, 5, 5, 7],
    [5, 5, 5, 5, 2],
    [5, 5, 7, 7, 5],
    [5, 5, 2, 5, 5],
    [5, 5, 2, 2, 2],
    [7, 1, 2, 4, 7],
    [0, 0, 7, 0, 0],
];

fn draw_text(canvas: &mut RgbaImage, x: u32, y: u32, text: &str, scale: u32) {
    let mut cx = x;
    for ch in text.chars() {
        let idx = match ch {
            'a'..='z' => ch as usize - 'a' as usize,
            '-' => 26,
            _ => {
                cx += 4 * scale;
                continue;
            }
        };
        for (row, bits) in FONT[idx].iter().enumerate() {
            for col in 0..3 {
                if bits >> (2 - col) & 1 == 1 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let (px, py) = (cx + col * scale + dx, y + row as u32 * scale + dy);
                            if px < canvas.width() && py < canvas.height() {
                                canvas.put_pixel(px, py, Rgba([255, 255, 255, 255]));
                            }
                        }
                    }
                }
            }
        }
        cx += 4 * scale;
    }
}

fn over(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    for (x, y, p) in src.enumerate_pixels() {
        let a = p.0[3] as f32 / 255.0;
        let d = dst.get_pixel_mut(ox + x, oy + y);
        for c in 0..3 {
            d.0[c] = (p.0[c] as f32 * a + d.0[c] as f32 * (1.0 - a)).round() as u8;
        }
    }
}

fn contact_sheet(icons: &[(String, RgbaImage)], out: &Path) {
    const COLS: u32 = 6;
    const HALF: u32 = 192;
    const CELL_W: u32 = HALF * 2;
    const CELL_H: u32 = 150;
    let rows = (icons.len() as u32).div_ceil(COLS);
    let mut sheet = RgbaImage::new(COLS * CELL_W, rows * CELL_H);
    for (i, (name, icon)) in icons.iter().enumerate() {
        let (cx, cy) = ((i as u32 % COLS) * CELL_W, (i as u32 / COLS) * CELL_H);
        for (k, bg) in [[0x1F, 0x29, 0x37], [0x3B, 0x1F, 0x4F]].iter().enumerate() {
            let (bx, by) = (cx + k as u32 * HALF, cy);
            for y in 0..CELL_H {
                for x in 0..HALF {
                    sheet.put_pixel(bx + x, by + y, Rgba([bg[0], bg[1], bg[2], 255]));
                }
            }
            over(&mut sheet, icon, bx + 4, by + 4);
            let small = imageops::resize(icon, 48, 48, FilterType::Lanczos3);
            over(&mut sheet, &small, bx + 4 + SIZE + 6, by + 4);
        }
        draw_text(&mut sheet, cx + 4, cy + SIZE + 10, name, 2);
    }
    sheet.save(out).expect("write contact sheet");
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let contact = std::env::args().nth(1).map(PathBuf::from);
    let mut all = Vec::new();
    for sheet in SHEETS {
        let img = image::open(root.join("icon-sheets").join(sheet.file))
            .expect("open sheet")
            .to_rgba8();
        let mut img = img;
        for p in sheet.patches {
            apply_patch(&mut img, p);
        }
        let tiles = find_tiles(&img);
        assert_eq!(tiles.len(), sheet.count, "{}: tile count", sheet.file);
        println!("{}: {} tiles", sheet.file, tiles.len());
        for (b, name) in tiles.iter().zip(sheet.names) {
            if name.is_empty() {
                continue;
            }
            let icon = make_icon(&img, *b);
            write_png(&root.join("icons").join(format!("{name}.png")), &icon);
            all.push((name.to_string(), icon));
        }
    }
    println!("wrote {} icons", all.len());
    if let Some(path) = contact {
        contact_sheet(&all, &path);
    }
}
