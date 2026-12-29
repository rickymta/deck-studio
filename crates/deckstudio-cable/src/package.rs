//! The files that came with the app. Its folder usually belongs to the user, so another program
//! of the user could change them: they are checked, and cannot be changed while the setup runs.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const SETUP: &str = "VBCABLE_Setup_x64.exe";
const FOLDER: &str = "vb-cable";
/// Others may read a file while it is open here, but not change, delete or rename it.
const FILE_SHARE_READ: u32 = 1;

/// Where the package is, if the app brings it. Never from outside: next to this program.
pub fn folder() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.join(FOLDER);
    folder.is_dir().then_some(folder)
}

/// The original package. Nobody can change its files, or move its folder, while this lives.
///
/// What remains: a program that already runs as this user could still put a new DLL beside the
/// setup after the check, where the user can write to the folder of the app.
#[derive(Debug)]
pub struct Package {
    folder: PathBuf,
    _files: Vec<File>,
}

impl Package {
    /// `sums` lists every file that must be there, in the format of `sha256sum`.
    pub fn open(folder: &Path, sums: &str) -> Result<Self, String> {
        let damaged = |why: String| {
            eprintln!("the VB-CABLE package is not used: {why}");
            DAMAGED.to_owned()
        };
        // Without links, which could lead somewhere else after the check.
        let folder = folder.canonicalize().map_err(|e| damaged(e.to_string()))?;
        let mut files = Vec::new();
        for line in sums.lines() {
            let (sum, name) = line
                .split_once("  ")
                .ok_or_else(|| damaged(format!("bad line {line:?}")))?;
            let file = open(&folder.join(name), sum);
            files.push(file.map_err(|why| damaged(format!("{name}: {why}")))?);
        }
        // A DLL that lies there would be loaded by the setup.
        let there = folder.read_dir().map_err(|e| damaged(e.to_string()))?;
        if there.count() != files.len() {
            return Err(damaged("there are other files, too".to_owned()));
        }
        Ok(Self {
            folder,
            _files: files,
        })
    }

    pub fn setup(&self) -> PathBuf {
        self.folder.join(SETUP)
    }
}

fn open(path: &Path, sum: &str) -> Result<File, String> {
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let found: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if found == sum {
        Ok(file)
    } else {
        Err("not the original".to_owned())
    }
}

const DAMAGED: &str = "The VB-CABLE setup that came with DeckStudio is damaged. Install DeckStudio again, or get VB-CABLE from VB-Audio.";

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    const SUMS: &str = "\
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  VBCABLE_Setup_x64.exe
2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae  a.cat
";

    fn original() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("vb-cable");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join(SETUP), "abc").unwrap();
        fs::write(folder.join("a.cat"), "foo").unwrap();
        (dir, folder)
    }

    #[test]
    fn the_original_cannot_be_swapped_while_it_is_used() {
        let (_dir, folder) = original();
        let package = Package::open(&folder, SUMS).unwrap();
        assert_eq!(fs::read(package.setup()).unwrap(), b"abc");
        for name in [SETUP, "a.cat"] {
            let file = folder.join(name);
            assert!(fs::write(&file, "evil").is_err());
            assert!(fs::remove_file(&file).is_err());
            assert!(fs::rename(&file, folder.join("b")).is_err());
        }
        assert!(fs::rename(&folder, folder.with_file_name("other")).is_err());
        drop(package);
        fs::write(folder.join(SETUP), "evil").unwrap();
    }

    #[test]
    fn anything_else_is_refused() {
        let (_dir, folder) = original();
        fs::write(folder.join("a.cat"), "fooo").unwrap();
        assert_eq!(Package::open(&folder, SUMS).unwrap_err(), DAMAGED);

        let (_dir, folder) = original();
        fs::remove_file(folder.join("a.cat")).unwrap();
        assert_eq!(Package::open(&folder, SUMS).unwrap_err(), DAMAGED);

        let (_dir, folder) = original();
        fs::write(folder.join("version.dll"), "evil").unwrap();
        assert_eq!(Package::open(&folder, SUMS).unwrap_err(), DAMAGED);

        assert!(Package::open(&folder.join("gone"), SUMS).is_err());
    }

    /// `VB_CABLE_PACKAGE` is the folder that `scripts/bundle-cable.mjs` made.
    #[test]
    #[ignore = "needs the package"]
    fn the_real_package_is_the_original() {
        let folder = std::env::var_os("VB_CABLE_PACKAGE").expect("VB_CABLE_PACKAGE");
        Package::open(Path::new(&folder), crate::FILES).unwrap();
    }
}
