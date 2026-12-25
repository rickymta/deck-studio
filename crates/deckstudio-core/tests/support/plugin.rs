//! A folder with the `fake_plugin` example as its program.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// `fake_plugin`, built into `<target>/<profile>/examples` by cargo test.
pub fn program() -> PathBuf {
    let name = file_name();
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|d| d.join("examples").join(&name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("example `fake_plugin` not built (looked above {exe:?})"))
}

pub fn file_name() -> String {
    format!("fake_plugin{}", std::env::consts::EXE_SUFFIX)
}

pub fn set_mode(dir: &Path, mode: &str) {
    std::fs::write(dir.join("mode"), mode).unwrap();
}

pub fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < deadline, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A release file: a zip with the given entries.
pub fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// `plugin.json` of the fake plugin, which plays the webcam: ids are a fixed list.
pub fn manifest(version: &str, setup: bool) -> serde_json::Value {
    serde_json::json!({
        "id": "webcam",
        "name": "Webcam",
        "version": version,
        "protocol": 1,
        "program": file_name(),
        "setup": setup,
    })
}

/// The release file of the fake plugin.
pub fn release(version: &str, setup: bool, more: &[(&str, &[u8])]) -> Vec<u8> {
    let manifest = manifest(version, setup).to_string();
    let program = std::fs::read(program()).unwrap();
    let name = file_name();
    let mut entries = vec![
        ("plugin.json", manifest.as_bytes()),
        (name.as_str(), &program[..]),
    ];
    entries.extend(more);
    zip(&entries)
}
