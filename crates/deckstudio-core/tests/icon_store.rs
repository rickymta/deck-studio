use std::collections::HashSet;
use std::io::Cursor;

use deckstudio_core::icon_store::{ICON_PX, IconError, IconStore, MAX_ICON_INPUT, MAX_ICON_PNG};
use image::{ImageFormat, Rgba, RgbaImage};

const REQUIRED: &[&str] = &[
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
    "back",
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
    "mic",
    "mic-off",
    "camera",
    "camera-off",
    "record",
    "stream",
    "scene",
    "source",
    "eye",
    "sound",
    "play-pause",
    "next",
    "prev",
    "volume-up",
    "volume",
    "volume-down",
    "mute",
    "folder",
    "page",
    "app",
    "link",
    "keyboard",
    "text",
];

fn encode(img: &RgbaImage, fmt: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    match fmt {
        // JPEG has no alpha channel.
        ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(img.clone())
            .to_rgb8()
            .write_to(&mut out, fmt)
            .unwrap(),
        _ => img.write_to(&mut out, fmt).unwrap(),
    }
    out.into_inner()
}

fn gradient(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255])
    })
}

fn open() -> (tempfile::TempDir, IconStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = IconStore::open(dir.path().join("icons")).unwrap();
    (dir, store)
}

fn dims(png: &[u8]) -> (u32, u32) {
    let img = image::load_from_memory_with_format(png, ImageFormat::Png).unwrap();
    (img.width(), img.height())
}

#[test]
fn import_png_resizes_to_128() {
    let (_d, store) = open();
    let hash = store
        .import(&encode(&gradient(300, 200), ImageFormat::Png))
        .unwrap();
    let png = store.get(&hash).unwrap();
    assert_eq!(dims(&png), (ICON_PX, ICON_PX));
}

#[test]
fn import_jpeg_and_webp() {
    let (_d, store) = open();
    let img = gradient(160, 160);
    for fmt in [ImageFormat::Jpeg, ImageFormat::WebP] {
        let hash = store.import(&encode(&img, fmt)).unwrap();
        assert_eq!(dims(&store.get(&hash).unwrap()), (128, 128), "{fmt:?}");
    }
}

#[test]
fn hash_is_stable_16_hex() {
    let (_d, store) = open();
    let bytes = encode(&gradient(64, 64), ImageFormat::Png);
    let a = store.import(&bytes).unwrap();
    let b = store.import(&bytes).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.len(), 16);
    assert!(a.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
}

#[test]
fn rejects_oversized_and_garbage() {
    let (_d, store) = open();
    let big = vec![0u8; MAX_ICON_INPUT + 1];
    assert!(matches!(store.import(&big), Err(IconError::TooLarge)));
    assert!(matches!(
        store.import(b"definitely not an image"),
        Err(IconError::Unsupported)
    ));
    // A valid PNG header followed by junk: recognised but undecodable.
    let mut bad = encode(&gradient(32, 32), ImageFormat::Png);
    bad.truncate(40);
    assert!(matches!(store.import(&bad), Err(IconError::Decode(_))));
    // GIF is recognised but not accepted.
    assert!(matches!(
        store.import(b"GIF89a\x01\x00\x01\x00"),
        Err(IconError::Unsupported)
    ));
}

#[test]
fn output_under_64kb() {
    let (_d, store) = open();
    // Pseudo-random noise, the worst case for PNG.
    let mut s: u32 = 0x1234_5678;
    let mut next = || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 24) as u8
    };
    let noisy = RgbaImage::from_fn(512, 512, |_, _| Rgba([next(), next(), next(), 255]));
    let hash = store.import(&encode(&noisy, ImageFormat::Png)).unwrap();
    let png = store.get(&hash).unwrap();
    assert!(png.len() <= MAX_ICON_PNG, "{} bytes", png.len());
    assert_eq!(dims(&png), (128, 128));
    let out = image::load_from_memory(&png).unwrap().to_rgba8();
    assert!(
        out.pixels().all(|p| p.0[3] == 255),
        "alpha must stay opaque"
    );
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn decompression_bomb_is_rejected() {
    let (_d, store) = open();
    let mut png = encode(&gradient(8, 8), ImageFormat::Png);
    // IHDR width/height live at bytes 16..24; claim 100000x100000.
    png[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    // Recompute the IHDR CRC (over type + data, bytes 12..29) so the decoder
    // gets past the checksum and actually meets the size limit.
    let crc = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    let err = store.import(&png).unwrap_err().to_string();
    assert!(err.to_lowercase().contains("limit"), "{err}");
}

#[test]
fn exif_orientation_is_applied() {
    let (_d, store) = open();
    // Left half red, right half blue; EXIF orientation 6 = rotate 90° CW,
    // so after applying it the top half is red and the bottom half blue.
    let img = RgbaImage::from_fn(64, 64, |x, _| {
        if x < 32 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let jpeg = encode(&img, ImageFormat::Jpeg);
    // Insert an APP1 Exif segment right after SOI.
    let mut exif =
        b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0".to_vec();
    let len = (exif.len() + 2) as u16;
    let mut with = vec![0xFF, 0xD8, 0xFF, 0xE1];
    with.extend_from_slice(&len.to_be_bytes());
    with.append(&mut exif);
    with.extend_from_slice(&jpeg[2..]);
    let hash = store.import(&with).unwrap();
    let out = image::load_from_memory(&store.get(&hash).unwrap())
        .unwrap()
        .to_rgba8();
    let top = out.get_pixel(64, 10).0;
    let bottom = out.get_pixel(64, 118).0;
    assert!(top[0] > 200 && top[2] < 60, "top should be red: {top:?}");
    assert!(
        bottom[2] > 200 && bottom[0] < 60,
        "bottom should be blue: {bottom:?}"
    );
}

#[test]
fn gc_removes_only_stale_tmp_files() {
    let dir = tempfile::tempdir().unwrap();
    let icons = dir.path().join("icons");
    let store = IconStore::open(icons.clone()).unwrap();
    let old = icons.join("0123456789abcdef.png.1.2.tmp");
    let fresh = icons.join("fedcba9876543210.png.1.3.tmp");
    std::fs::write(&old, b"x").unwrap();
    std::fs::write(&fresh, b"x").unwrap();
    let two_hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(two_hours_ago)
        .unwrap();
    store.gc(&HashSet::new()).unwrap();
    assert!(!old.exists());
    assert!(fresh.exists());
}

#[test]
fn builtin_names_include_required_set() {
    let (_d, store) = open();
    let names: HashSet<String> = store.builtin_names().into_iter().collect();
    for n in REQUIRED {
        assert!(names.contains(*n), "missing builtin {n}");
        let hash = store.builtin_hash(n).unwrap();
        let png = store.get(&hash).unwrap();
        assert_eq!(dims(&png), (128, 128), "{n}");
        assert!(png.len() <= MAX_ICON_PNG, "{n}");
    }
    assert!(store.builtin_hash("no-such-icon").is_none());
}

#[test]
fn gc_removes_orphans_keeps_builtin() {
    let (_d, store) = open();
    let keep_hash = store
        .import(&encode(&gradient(50, 50), ImageFormat::Png))
        .unwrap();
    let drop_hash = store
        .import(&encode(&gradient(70, 40), ImageFormat::Png))
        .unwrap();
    assert_ne!(keep_hash, drop_hash);
    let keep: HashSet<String> = [keep_hash.clone()].into();
    assert_eq!(store.gc(&keep).unwrap(), 1);
    assert!(store.get(&keep_hash).is_some());
    assert!(store.get(&drop_hash).is_none());
    let b = store.builtin_hash("copy").unwrap();
    assert!(store.get(&b).is_some());
    assert_eq!(store.gc(&keep).unwrap(), 0);
}

#[test]
fn get_rejects_non_hash_names() {
    let (_d, store) = open();
    assert!(store.get("../deck").is_none());
    assert!(store.get("").is_none());
}

#[test]
fn transient_icons_are_served_and_capped_at_4() {
    let (d, store) = open();
    let png = |n: u32| encode(&gradient(20 + n, 20), ImageFormat::Png);
    let hashes: Vec<String> = (0..4).map(|n| store.put_transient(png(n))).collect();
    for (n, hash) in (0..).zip(&hashes) {
        assert_eq!(store.get(hash).unwrap(), png(n), "entry {n}");
    }
    // Putting a kept image again adds nothing: it only becomes the newest.
    assert_eq!(store.put_transient(png(0)), hashes[0]);
    assert!(hashes.iter().all(|h| store.get(h).is_some()));
    // A fifth image drops the oldest one, which is now image 1.
    let fifth = store.put_transient(png(4));
    assert_eq!(store.get(&fifth).unwrap(), png(4));
    assert!(store.get(&hashes[1]).is_none());
    for i in [0, 2, 3] {
        assert!(store.get(&hashes[i]).is_some(), "entry {i}");
    }
    // Memory only.
    let files = std::fs::read_dir(d.path().join("icons")).unwrap().count();
    assert_eq!(files, 0);
}

#[test]
fn transient_hash_matches_import() {
    let (_d, store) = open();
    let hash = store
        .import(&encode(&gradient(50, 50), ImageFormat::Png))
        .unwrap();
    let stored = store.get(&hash).unwrap();
    assert_eq!(store.put_transient(stored), hash);
}
