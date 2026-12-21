use std::collections::HashSet;
use std::io::Cursor;

use deckstudio_core::icon_store::{ICON_PX, IconError, IconStore, MAX_ICON_INPUT, MAX_ICON_PNG};
use image::{ImageFormat, Rgba, RgbaImage};

const REQUIRED: &[&str] = &[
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
