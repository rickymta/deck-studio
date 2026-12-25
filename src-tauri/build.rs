use std::path::Path;

/// File in the format of `sha256sum` with the plugins of this release (see release.yml).
const SUMS: &str = "DECKSTUDIO_PLUGIN_SUMS";

fn main() {
    embed_plugin_sums();
    let target = std::env::var("TARGET").expect("cargo sets TARGET");
    println!("cargo:rustc-env=DECKSTUDIO_TARGET={target}");
    tauri_build::build()
}

/// Puts the list where `plugins_cmd.rs` includes it: empty in a build that is not a release.
/// A list that cannot be used fails the build, or the release would have no plugins.
fn embed_plugin_sums() {
    println!("cargo:rerun-if-env-changed={SUMS}");
    let list = match std::env::var(SUMS) {
        Ok(path) if !path.is_empty() => {
            println!("cargo:rerun-if-changed={path}");
            let list = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{SUMS}: cannot read {path}: {e}"));
            assert!(!list.trim().is_empty(), "{SUMS}: {path} is empty");
            for line in list.lines() {
                assert!(is_sum(line), "{SUMS}: not a line of sha256sum: {line:?}");
            }
            list
        }
        _ => String::new(),
    };
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out).join("plugin-sums.txt"), list).expect("cannot write OUT_DIR");
}

fn is_sum(line: &str) -> bool {
    line.split_once(' ').is_some_and(|(sum, file)| {
        let file = file.trim_start_matches([' ', '*']);
        sum.len() == 64
            && sum.bytes().all(|b| b.is_ascii_hexdigit())
            && file.starts_with("deckstudio-plugin-")
            && file.ends_with(".zip")
    })
}
