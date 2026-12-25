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
