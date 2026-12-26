//! Gets the release file of a plugin, checks it and puts it in place.
//!
//! Next to the folder `<id>` of a plugin there may be, only while it is installed or removed (or
//! after DeckStudio was killed then, see [`Installer::recover`]): `.new-<id>`, `.old-<id>` and the
//! file `.unfinished-<id>`, which says that `<id>` is not to be used. No plugin id starts with a dot.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use deckstudio_plugin::{Manifest, PROTOCOL};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::process::{no_window, start};
use crate::runner::read_lines;

const MANIFEST: &str = "plugin.json";
/// Most bytes and files a plugin may have, unpacked.
const MAX_UNPACKED: u64 = 512 * 1024 * 1024;
const MAX_FILES: usize = 1000;
/// `--install` may wait for the user to allow it.
const SETUP_LIMIT: Duration = Duration::from_secs(5 * 60);

/// Downloads the file of this name that belongs to the release of the app. May block.
pub trait Fetch: Send + Sync {
    /// # Errors
    /// A sentence for the user.
    fn fetch(&self, file: &str) -> Result<Vec<u8>, String>;
}

/// What the app knows about the plugins released with it.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// The Rust target triple of the app.
    pub target: String,
    /// SHA-256 (lower-case hex) by file name; empty in a build that is not a release.
    sums: HashMap<String, String>,
}

impl Release {
    /// `sums` is in the format of `sha256sum`.
    pub fn new(version: &str, target: &str, sums: &str) -> Self {
        let sums = sums
            .lines()
            .filter_map(|line| line.split_once(char::is_whitespace))
            .map(|(sum, file)| {
                let file = file.trim_start().trim_start_matches('*').trim_end();
                (file.to_owned(), sum.to_ascii_lowercase())
            })
            .collect();
        Self {
            version: version.to_owned(),
            target: target.to_owned(),
            sums,
        }
    }

    pub fn file_name(&self, id: &str) -> String {
        format!(
            "deckstudio-plugin-{id}_{}_{}.zip",
            self.version, self.target
        )
    }

    /// Whether the release has this plugin; true for all in a build that is not one.
    pub(super) fn has(&self, id: &str) -> bool {
        self.sums.is_empty() || self.sums.contains_key(&self.file_name(id))
    }

    /// Whether this app may run what is installed.
    pub(super) fn fits(&self, manifest: &Manifest) -> bool {
        manifest.version == self.version && manifest.protocol == PROTOCOL
    }
}

pub(super) struct Installer {
    /// The folder of all plugins.
    pub root: PathBuf,
    pub release: Release,
    /// Takes the files from here instead; only in a build without a list of hashes.
    pub local: Option<PathBuf>,
    pub fetch: Arc<dyn Fetch>,
}

impl Installer {
    pub(super) fn folder(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// What is in the folder of the plugin, if it is one.
    pub(super) fn installed(&self, id: &str) -> Option<Manifest> {
        let folder = self.folder(id);
        match read_manifest(&folder, id) {
            Ok(manifest) => Some(manifest),
            Err(e) => {
                if folder.exists() {
                    tracing::warn!("plugin {id} is not usable: {e}");
                }
                None
            }
        }
    }

    /// Cleans up after a DeckStudio that was killed while it installed or removed the plugin.
    pub(super) fn recover(&self, id: &str) {
        let (folder, old) = (self.folder(id), self.beside("old", id));
        let unfinished = self.beside("unfinished", id);
        let undo = || {
            if unfinished.exists() {
                delete(&folder)?;
            }
            if !folder.exists() && old.exists() {
                rename(&old, &folder)?;
            }
            delete(&old)?;
            delete(&self.beside("new", id))?;
            delete(&unfinished)
        };
        if let Err(e) = undo() {
            tracing::warn!("cannot clean up the folders of plugin {id}: {e}");
        }
    }

    fn beside(&self, what: &str, id: &str) -> PathBuf {
        self.root.join(format!(".{what}-{id}"))
    }

    /// The release file of the plugin, checked.
    pub(super) fn get(&self, id: &str, name: &str) -> Result<Vec<u8>, String> {
        let file = self.release.file_name(id);
        if self.release.sums.is_empty() {
            let Some(local) = &self.local else {
                return Err(format!(
                    "This build of DeckStudio cannot download plugins. Set DECKSTUDIO_PLUGINS_DIR \
                     to a folder with {file}"
                ));
            };
            let path = local.join(&file);
            return std::fs::read(&path)
                .map_err(|e| format!("Cannot read {}: {e}", path.display()));
        }
        let Some(expected) = self.release.sums.get(&file) else {
            return Err(format!("{name} is not available for this computer"));
        };
        let bytes = self.fetch.fetch(&file)?;
        let actual: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual != *expected {
            tracing::warn!("{file} has the SHA-256 {actual}, expected {expected}");
            return Err(format!(
                "The downloaded file of {name} is damaged or not the original. Try again"
            ));
        }
        Ok(bytes)
    }

    /// Unpacks a checked release file in place of what is installed, and sets it up. The plugin must
    /// not run. On any error the plugin is as it was before.
    pub(super) fn install(&self, id: &str, bytes: &[u8]) -> Result<Manifest, String> {
        let new = self.beside("new", id);
        let unpacked = delete(&new)
            .map_err(|e| e.to_string())
            .and_then(|()| unpack(bytes, &new))
            .and_then(|()| read_manifest(&new, id));
        let manifest = unpacked.and_then(|manifest| {
            if self.release.fits(&manifest) {
                Ok(manifest)
            } else {
                Err("it belongs to another version of DeckStudio".to_owned())
            }
        });
        let result = match manifest {
            Ok(manifest) => self.put_in_place(id, &new, &manifest).map(|()| manifest),
            Err(e) => Err(format!("The plugin cannot be used: {e}")),
        };
        if result.is_err()
            && let Err(e) = delete(&new)
        {
            tracing::warn!("cannot delete {}: {e}", new.display());
        }
        result
    }

    fn put_in_place(&self, id: &str, new: &Path, manifest: &Manifest) -> Result<(), String> {
        let (folder, old) = (self.folder(id), self.beside("old", id));
        let unfinished = self.beside("unfinished", id);
        let swap = || {
            delete(&old)?;
            if folder.exists() {
                rename(&folder, &old)?;
            }
            std::fs::write(&unfinished, "")?;
            rename(new, &folder)
        };
        let done = swap()
            .map_err(|e| format!("Cannot write the files of {}: {e}", manifest.name))
            .and_then(|()| run_setup(&folder, manifest, "--install"));
        if done.is_ok()
            && let Err(e) = std::fs::remove_file(&unfinished)
        {
            self.recover(id);
            return Err(format!("Cannot write the files of {}: {e}", manifest.name));
        }
        // Undoes an unfinished one; only deletes what is left over otherwise.
        self.recover(id);
        done
    }

    /// Takes the plugin off the computer, but not its settings. It must not run.
    pub(super) fn remove(&self, id: &str, manifest: &Manifest) -> Result<(), String> {
        let folder = self.folder(id);
        run_setup(&folder, manifest, "--uninstall")?;
        // Moved first: a folder that is only half deleted would still look like a plugin.
        let gone = self.beside("new", id);
        delete(&gone)
            .and_then(|()| rename(&folder, &gone))
            .map_err(|e| format!("Cannot delete the files of {}: {e}", manifest.name))?;
        if let Err(e) = delete(&gone) {
            // The next start tries again.
            tracing::warn!("cannot delete {}: {e}", gone.display());
        }
        Ok(())
    }
}

/// Whether `name` is a plain file name on every system.
fn is_plain(name: &str) -> bool {
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
    !name.is_empty() && name.bytes().all(fine) && !name.starts_with('.') && !name.ends_with('.')
}

fn read_manifest(folder: &Path, id: &str) -> Result<Manifest, String> {
    let bytes = std::fs::read(folder.join(MANIFEST)).map_err(|e| format!("{MANIFEST}: {e}"))?;
    let manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("{MANIFEST}: {e}"))?;
    if manifest.id != id {
        return Err(format!("it is the plugin {}", manifest.id));
    }
    if !is_plain(&manifest.program) || !folder.join(&manifest.program).is_file() {
        return Err("its program is missing".to_owned());
    }
    Ok(manifest)
}

/// Unpacks into the new folder `to`. Only files at the top level are allowed.
fn unpack(bytes: &[u8], to: &Path) -> Result<(), String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if zip.len() > MAX_FILES {
        return Err("it has too many files".to_owned());
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut left = MAX_UNPACKED;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if !entry.is_file() || !is_plain(&name) {
            return Err(format!("{name:?} is not allowed in it"));
        }
        let path = to.join(&name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("{name}: {e}"))?;
        // The size in the header may be a lie.
        let written = std::io::copy(&mut entry.by_ref().take(left + 1), &mut file)
            .map_err(|e| format!("{name}: {e}"))?;
        left = left
            .checked_sub(written)
            .ok_or_else(|| "it is too large".to_owned())?;
        if entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0) {
            executable(&path).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    let program = read_manifest_program(to);
    if let Some(program) = program {
        executable(&program).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The program of the plugin in `folder`: a zip made on Windows does not say that it is one.
fn read_manifest_program(folder: &Path) -> Option<PathBuf> {
    let manifest = std::fs::read(folder.join(MANIFEST)).ok()?;
    let manifest: Manifest = serde_json::from_slice(&manifest).ok()?;
    let program = folder.join(&manifest.program);
    (is_plain(&manifest.program) && program.is_file()).then_some(program)
}

fn executable(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Runs `--install` or `--uninstall`, if the plugin has them, and waits.
fn run_setup(folder: &Path, manifest: &Manifest, step: &str) -> Result<(), String> {
    if !manifest.setup {
        return Ok(());
    }
    let name = &manifest.name;
    let mut command = Command::new(folder.join(&manifest.program));
    command
        .arg(step)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut command);
    let mut child = start(&mut command)
        .map_err(|e| format!("The setup of {name} could not be started: {e}"))?;
    if let Some(stderr) = child.stderr.take() {
        let line_of = format!("plugin {} {step}", manifest.id);
        std::thread::spawn(move || {
            read_lines(stderr, |line| {
                tracing::info!("{line_of}: {line}");
                true
            });
        });
    }
    let until = Instant::now() + SETUP_LIMIT;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => {
                tracing::warn!("plugin {} {step}: {status}", manifest.id);
                return Err(format!(
                    "The setup of {name} did not finish. If Windows asks for permission, allow it"
                ));
            }
            None if Instant::now() >= until => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("The setup of {name} took too long"));
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Deletes a file or folder, if it is there.
fn delete(path: &Path) -> std::io::Result<()> {
    patiently(|| {
        let result = match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
            Ok(_) => std::fs::remove_file(path),
            Err(e) => Err(e),
        };
        match result {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    })
}

fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    patiently(|| std::fs::rename(from, to))
}

/// On Windows a virus scanner (or a program that just ended) may hold new files for a moment.
fn patiently(f: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    let tries = if cfg!(windows) { 20 } else { 1 };
    for _ in 1..tries {
        match f() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
    f()
}
