//! Finds a program on `PATH` the way a shell would (no extra crate).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// The first match of `name` on the process `PATH` (and `PATHEXT` on Windows).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let pathext = std::env::var("PATHEXT").ok();
    which_in(name, &path, pathext.as_deref())
}

/// Same as [`which`] with the search path and extensions given (testable).
/// `pathext` is only used on Windows; `None` means the usual default.
pub fn which_in(name: &str, path: &OsStr, pathext: Option<&str>) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let exts: Vec<String> = if cfg!(windows) {
        pathext
            .unwrap_or(DEFAULT_PATHEXT)
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    for dir in std::env::split_paths(path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let exact = dir.join(name);
        if is_program(&exact) {
            return Some(exact);
        }
        for ext in &exts {
            if name
                .to_ascii_lowercase()
                .ends_with(&ext.to_ascii_lowercase())
            {
                continue;
            }
            if let Some(found) = find_ignoring_case(&dir, &format!("{name}{ext}")) {
                return Some(found);
            }
        }
    }
    None
}

/// `dir/file` compared case-insensitively (Windows file names are).
fn find_ignoring_case(dir: &Path, file: &str) -> Option<PathBuf> {
    let direct = dir.join(file);
    if is_program(&direct) {
        return Some(direct);
    }
    if !cfg!(windows) {
        return None;
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(file))
        .map(|e| e.path())
        .filter(|p| is_program(p))
}

#[cfg(unix)]
fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(dir: &Path, name: &str, executable: bool) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if executable { 0o755 } else { 0o644 };
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        #[cfg(not(unix))]
        let _ = executable;
        p
    }

    /// Windows file names are case-insensitive: the found path may differ in case.
    fn same(a: Option<std::path::PathBuf>, b: &Path) -> bool {
        a.is_some_and(|a| a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
    }

    fn joined(dirs: &[&Path]) -> std::ffi::OsString {
        std::env::join_paths(dirs).unwrap()
    }

    #[test]
    fn finds_the_first_directory_with_the_program() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "tool.exe" } else { "tool" };
        let in_b = make(b.path(), name, true);
        let path = joined(&[a.path(), b.path()]);
        assert!(same(which_in("tool", &path, None), &in_b));
        let in_a = make(a.path(), name, true);
        assert!(same(which_in("tool", &path, None), &in_a));
    }

    #[test]
    fn missing_or_empty_name_is_none() {
        let a = tempfile::tempdir().unwrap();
        let path = joined(&[a.path()]);
        assert_eq!(which_in("nothing", &path, None), None);
        assert_eq!(which_in("", &path, None), None);
    }

    #[test]
    fn directories_are_not_programs() {
        let a = tempfile::tempdir().unwrap();
        std::fs::create_dir(a.path().join("tool")).unwrap();
        assert_eq!(which_in("tool", &joined(&[a.path()]), None), None);
    }

    #[cfg(unix)]
    #[test]
    fn unix_needs_the_executable_bit() {
        let a = tempfile::tempdir().unwrap();
        make(a.path(), "plain", false);
        assert_eq!(which_in("plain", &joined(&[a.path()]), None), None);
        let ok = make(a.path(), "run", true);
        assert_eq!(which_in("run", &joined(&[a.path()]), None), Some(ok));
    }

    #[cfg(windows)]
    #[test]
    fn windows_tries_pathext_case_insensitively() {
        let a = tempfile::tempdir().unwrap();
        let p = make(a.path(), "Tool.EXE", true);
        let found = which_in("tool", &joined(&[a.path()]), Some(".COM;.exe"));
        assert!(same(found, &p));
        assert_eq!(which_in("tool", &joined(&[a.path()]), Some(".CMD")), None);
    }
}
