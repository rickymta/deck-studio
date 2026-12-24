//! Button image store: imports user images as 128×128 PNGs addressed by hash
//! (`icons/<hash>.png`) and serves DeckStudio's built-in icon set.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::imageops::FilterType as Resize;
use image::{
    ExtendedColorType, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits, RgbaImage,
};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::devices::StoreError;

pub const ICON_PX: u32 = 128;
pub const MAX_ICON_INPUT: usize = 10 * 1024 * 1024;
pub const MAX_ICON_PNG: usize = 64 * 1024;

/// Most transient images (album covers) kept in memory.
const MAX_TRANSIENT: usize = 4;

/// Temp files older than this are leftovers of a crashed write.
const STALE_TMP_AGE: std::time::Duration = std::time::Duration::from_secs(3600);

/// Pixel-dimension and memory caps applied while decoding untrusted images.
const MAX_DECODE_DIM: u32 = 8192;
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum IconError {
    #[error("image is larger than 10 MB")]
    TooLarge,
    #[error("unsupported image format (use PNG, JPEG or WebP)")]
    Unsupported,
    #[error("cannot decode image: {0}")]
    Decode(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// DeckStudio's own icon set, rendered from `assets/icons/*.svg` by
/// `examples/render_icons.rs`. Sorted by name.
static BUILTIN: &[(&str, &[u8])] = &[
    (
        "ai-assistant",
        include_bytes!("../assets/icons/ai-assistant.png"),
    ),
    (
        "always-on-top",
        include_bytes!("../assets/icons/always-on-top.png"),
    ),
    ("app", include_bytes!("../assets/icons/app.png")),
    ("back", include_bytes!("../assets/icons/back.png")),
    (
        "blur-background",
        include_bytes!("../assets/icons/blur-background.png"),
    ),
    (
        "brightness-down",
        include_bytes!("../assets/icons/brightness-down.png"),
    ),
    (
        "brightness-up",
        include_bytes!("../assets/icons/brightness-up.png"),
    ),
    ("browser", include_bytes!("../assets/icons/browser.png")),
    (
        "calculator",
        include_bytes!("../assets/icons/calculator.png"),
    ),
    ("camera", include_bytes!("../assets/icons/camera.png")),
    (
        "camera-off",
        include_bytes!("../assets/icons/camera-off.png"),
    ),
    (
        "camera-toggle",
        include_bytes!("../assets/icons/camera-toggle.png"),
    ),
    ("chat", include_bytes!("../assets/icons/chat.png")),
    (
        "clean-desktop",
        include_bytes!("../assets/icons/clean-desktop.png"),
    ),
    (
        "comment-code",
        include_bytes!("../assets/icons/comment-code.png"),
    ),
    ("copy", include_bytes!("../assets/icons/copy.png")),
    ("cpu", include_bytes!("../assets/icons/cpu.png")),
    ("cut", include_bytes!("../assets/icons/cut.png")),
    ("debug", include_bytes!("../assets/icons/debug.png")),
    ("desktop", include_bytes!("../assets/icons/desktop.png")),
    ("dnd", include_bytes!("../assets/icons/dnd.png")),
    ("eye", include_bytes!("../assets/icons/eye.png")),
    ("find", include_bytes!("../assets/icons/find.png")),
    ("folder", include_bytes!("../assets/icons/folder.png")),
    (
        "format-code",
        include_bytes!("../assets/icons/format-code.png"),
    ),
    (
        "git-commit",
        include_bytes!("../assets/icons/git-commit.png"),
    ),
    ("git-pull", include_bytes!("../assets/icons/git-pull.png")),
    ("git-push", include_bytes!("../assets/icons/git-push.png")),
    ("gpu", include_bytes!("../assets/icons/gpu.png")),
    (
        "inspect-logs",
        include_bytes!("../assets/icons/inspect-logs.png"),
    ),
    ("keyboard", include_bytes!("../assets/icons/keyboard.png")),
    (
        "leave-call",
        include_bytes!("../assets/icons/leave-call.png"),
    ),
    ("link", include_bytes!("../assets/icons/link.png")),
    ("lock", include_bytes!("../assets/icons/lock.png")),
    (
        "lock-aspect",
        include_bytes!("../assets/icons/lock-aspect.png"),
    ),
    ("mail", include_bytes!("../assets/icons/mail.png")),
    ("maximize", include_bytes!("../assets/icons/maximize.png")),
    ("mic", include_bytes!("../assets/icons/mic.png")),
    ("mic-off", include_bytes!("../assets/icons/mic-off.png")),
    ("minimize", include_bytes!("../assets/icons/minimize.png")),
    ("mute", include_bytes!("../assets/icons/mute.png")),
    ("mute-all", include_bytes!("../assets/icons/mute-all.png")),
    ("network", include_bytes!("../assets/icons/network.png")),
    (
        "new-desktop",
        include_bytes!("../assets/icons/new-desktop.png"),
    ),
    ("next", include_bytes!("../assets/icons/next.png")),
    (
        "next-desktop",
        include_bytes!("../assets/icons/next-desktop.png"),
    ),
    (
        "next-screen",
        include_bytes!("../assets/icons/next-screen.png"),
    ),
    ("page", include_bytes!("../assets/icons/page.png")),
    (
        "participants",
        include_bytes!("../assets/icons/participants.png"),
    ),
    ("paste", include_bytes!("../assets/icons/paste.png")),
    (
        "play-pause",
        include_bytes!("../assets/icons/play-pause.png"),
    ),
    ("prev", include_bytes!("../assets/icons/prev.png")),
    (
        "prev-desktop",
        include_bytes!("../assets/icons/prev-desktop.png"),
    ),
    (
        "push-to-talk",
        include_bytes!("../assets/icons/push-to-talk.png"),
    ),
    (
        "raise-hand",
        include_bytes!("../assets/icons/raise-hand.png"),
    ),
    ("ram", include_bytes!("../assets/icons/ram.png")),
    ("reactions", include_bytes!("../assets/icons/reactions.png")),
    ("record", include_bytes!("../assets/icons/record.png")),
    (
        "record-meeting",
        include_bytes!("../assets/icons/record-meeting.png"),
    ),
    ("redo", include_bytes!("../assets/icons/redo.png")),
    ("restart", include_bytes!("../assets/icons/restart.png")),
    ("run-build", include_bytes!("../assets/icons/run-build.png")),
    ("save", include_bytes!("../assets/icons/save.png")),
    ("scene", include_bytes!("../assets/icons/scene.png")),
    (
        "schedule-call",
        include_bytes!("../assets/icons/schedule-call.png"),
    ),
    (
        "screenshot",
        include_bytes!("../assets/icons/screenshot.png"),
    ),
    (
        "search-files",
        include_bytes!("../assets/icons/search-files.png"),
    ),
    (
        "select-all",
        include_bytes!("../assets/icons/select-all.png"),
    ),
    (
        "share-screen",
        include_bytes!("../assets/icons/share-screen.png"),
    ),
    ("shutdown", include_bytes!("../assets/icons/shutdown.png")),
    ("sleep", include_bytes!("../assets/icons/sleep.png")),
    (
        "smart-light",
        include_bytes!("../assets/icons/smart-light.png"),
    ),
    ("snap-left", include_bytes!("../assets/icons/snap-left.png")),
    (
        "snap-right",
        include_bytes!("../assets/icons/snap-right.png"),
    ),
    ("sound", include_bytes!("../assets/icons/sound.png")),
    ("source", include_bytes!("../assets/icons/source.png")),
    ("stop", include_bytes!("../assets/icons/stop.png")),
    ("stream", include_bytes!("../assets/icons/stream.png")),
    (
        "switch-window",
        include_bytes!("../assets/icons/switch-window.png"),
    ),
    ("tab-close", include_bytes!("../assets/icons/tab-close.png")),
    ("tab-new", include_bytes!("../assets/icons/tab-new.png")),
    (
        "tab-reopen",
        include_bytes!("../assets/icons/tab-reopen.png"),
    ),
    ("terminal", include_bytes!("../assets/icons/terminal.png")),
    ("text", include_bytes!("../assets/icons/text.png")),
    (
        "tile-windows",
        include_bytes!("../assets/icons/tile-windows.png"),
    ),
    ("timer", include_bytes!("../assets/icons/timer.png")),
    ("undo", include_bytes!("../assets/icons/undo.png")),
    ("volume", include_bytes!("../assets/icons/volume.png")),
    (
        "volume-down",
        include_bytes!("../assets/icons/volume-down.png"),
    ),
    ("volume-up", include_bytes!("../assets/icons/volume-up.png")),
    ("zoom-in", include_bytes!("../assets/icons/zoom-in.png")),
    ("zoom-out", include_bytes!("../assets/icons/zoom-out.png")),
];

pub struct IconStore {
    dir: PathBuf,
    /// builtin name → hash
    names: HashMap<&'static str, String>,
    /// hash → builtin PNG bytes
    by_hash: HashMap<String, &'static [u8]>,
    /// (hash, PNG bytes) kept in memory only, oldest first
    transient: Mutex<VecDeque<(String, Vec<u8>)>>,
}

impl IconStore {
    /// Creates `dir` if needed and indexes the built-in icons by hash.
    pub fn open(dir: PathBuf) -> Result<Self, StoreError> {
        std::fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;
        let mut names = HashMap::new();
        let mut by_hash = HashMap::new();
        for (name, bytes) in BUILTIN {
            let hash = hash_png(bytes);
            names.insert(*name, hash.clone());
            by_hash.insert(hash, *bytes);
        }
        Ok(Self {
            dir,
            names,
            by_hash,
            transient: Mutex::default(),
        })
    }

    /// Decodes, centre-crops to a square, resizes to 128×128 and stores the
    /// PNG. Returns its hash.
    pub fn import(&self, bytes: &[u8]) -> Result<String, IconError> {
        if bytes.len() > MAX_ICON_INPUT {
            return Err(IconError::TooLarge);
        }
        let png = encode_small(&decode_square(bytes, ICON_PX)?)?;
        let hash = hash_png(&png);
        if !self.by_hash.contains_key(&hash) {
            let path = self.file(&hash);
            if !path.exists() {
                write_bytes_atomic(&path, &png)?;
            }
        }
        Ok(hash)
    }

    /// Keeps `png` in memory only (the newest 4 transient entries) and returns its hash, in
    /// the same format as [`import`](Self::import). [`get`](Self::get) serves these too.
    pub fn put_transient(&self, png: Vec<u8>) -> String {
        let hash = hash_png(&png);
        let mut kept = self.transient();
        // Putting an image again makes it the newest.
        kept.retain(|(h, _)| *h != hash);
        if kept.len() == MAX_TRANSIENT {
            kept.pop_front();
        }
        kept.push_back((hash.clone(), png));
        hash
    }

    pub fn get(&self, hash: &str) -> Option<Vec<u8>> {
        if !is_hash(hash) {
            return None;
        }
        if let Some(b) = self.by_hash.get(hash) {
            return Some(b.to_vec());
        }
        if let Some((_, png)) = self.transient().iter().find(|(h, _)| h == hash) {
            return Some(png.clone());
        }
        std::fs::read(self.file(hash)).ok()
    }

    pub fn builtin_hash(&self, name: &str) -> Option<String> {
        self.names.get(name).cloned()
    }

    pub fn builtin_names(&self) -> Vec<String> {
        BUILTIN.iter().map(|(n, _)| (*n).to_string()).collect()
    }

    /// Deletes stored icons whose hash is not in `keep`. Built-ins live in
    /// memory and are never touched. Returns the number removed.
    pub fn gc(&self, keep: &HashSet<String>) -> Result<usize, StoreError> {
        let io = |source| StoreError::Io {
            path: self.dir.clone(),
            source,
        };
        let mut removed = 0;
        for entry in std::fs::read_dir(&self.dir).map_err(io)? {
            let path = entry.map_err(io)?.path();
            if path.extension().is_some_and(|e| e == "tmp") {
                // Only abandoned temp files: a fresh one may belong to a
                // concurrent import. Errors are irrelevant here.
                let stale = entry_age(&path).is_some_and(|age| age >= STALE_TMP_AGE);
                if stale {
                    let _ = std::fs::remove_file(&path);
                }
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str());
            let is_png = path.extension().is_some_and(|e| e == "png");
            let Some(stem) = stem.filter(|s| is_png && is_hash(s)) else {
                continue;
            };
            if !keep.contains(stem) && !self.by_hash.contains_key(stem) {
                std::fs::remove_file(&path).map_err(|source| StoreError::Io {
                    path: path.clone(),
                    source,
                })?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn transient(&self) -> MutexGuard<'_, VecDeque<(String, Vec<u8>)>> {
        self.transient
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, hash: &str) -> PathBuf {
        self.dir.join(format!("{hash}.png"))
    }
}

fn entry_age(path: &Path) -> Option<std::time::Duration> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    std::time::SystemTime::now().duration_since(modified).ok()
}

fn is_hash(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn hash_png(png: &[u8]) -> String {
    let digest = Sha256::digest(png);
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Decodes an untrusted PNG, JPEG or WebP within size and memory limits, applies its
/// orientation, crops the centre square and scales that to `px`×`px`. Cropping comes
/// first, so an extremely long image never gets a huge scaled copy.
pub fn decode_square(bytes: &[u8], px: u32) -> Result<RgbaImage, IconError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| IconError::Decode(e.to_string()))?;
    match reader.format() {
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) => {}
        _ => return Err(IconError::Unsupported),
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODE_DIM);
    limits.max_image_height = Some(MAX_DECODE_DIM);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let dec_err = |e: image::ImageError| IconError::Decode(e.to_string());
    let mut decoder = reader.into_decoder().map_err(dec_err)?;
    let orientation = decoder.orientation().map_err(dec_err)?;
    let mut img = image::DynamicImage::from_decoder(decoder).map_err(dec_err)?;
    img.apply_orientation(orientation);
    let img = img.to_rgba8();

    let (w, h) = img.dimensions();
    let side = w.min(h);
    let cropped =
        image::imageops::crop_imm(&img, (w - side) / 2, (h - side) / 2, side, side).to_image();
    let mut out = image::imageops::resize(&cropped, px, px, Resize::Lanczos3);
    // Lanczos can overshoot; keep colours of fully transparent pixels tidy.
    for p in out.pixels_mut() {
        if p.0[3] == 0 {
            p.0 = [0, 0, 0, 0];
        }
    }
    Ok(out)
}

/// Encodes with maximum compression; if the result is still over the limit
/// (noisy photos), drops low bits of each channel until it fits.
fn encode_small(img: &RgbaImage) -> Result<Vec<u8>, IconError> {
    let mut png = encode_png(img)?;
    let mut bits = 7u8;
    while png.len() > MAX_ICON_PNG && bits >= 2 {
        let mask = !((1u16 << (8 - bits)) - 1) as u8;
        let mut reduced = img.clone();
        for p in reduced.pixels_mut() {
            // Round to nearest level, saturating at 255.
            let half = (1u16 << (7 - bits)) as u8;
            // Alpha is left exact.
            for c in &mut p.0[..3] {
                *c = (c.saturating_add(half)) & mask;
            }
        }
        png = encode_png(&reduced)?;
        bits -= 1;
    }
    if png.len() > MAX_ICON_PNG {
        return Err(IconError::Decode(
            "image cannot be compressed below 64 KB".into(),
        ));
    }
    Ok(png)
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, IconError> {
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| IconError::Decode(e.to_string()))?;
    Ok(out)
}

fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let io = |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    };
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(format!(".{}.{n}.tmp", std::process::id()));
    let tmp = path.with_file_name(tmp_name);
    let result = (|| {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(io)
}
