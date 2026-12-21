//! OBS connection settings (`obs.json`) and the OBS password store.
//!
//! The password is never part of [`ObsSettings`]; it lives behind a
//! [`SecretStore`] (the OS keyring in the app, [`FileSecretStore`] as the
//! fallback).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::devices::StoreError;
use crate::persist::write_atomic;

const EVENT_CAPACITY: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ObsSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
}

impl Default for ObsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".into(),
            port: 4455,
        }
    }
}

/// Where the OBS password is kept. Errors are plain strings and must never
/// contain the password.
pub trait SecretStore: Send + Sync {
    fn get(&self) -> Result<Option<String>, String>;
    /// `None` removes the stored password.
    fn set(&self, password: Option<&str>) -> Result<(), String>;
    /// True when this is not the OS secret store (the UI warns about it).
    fn is_fallback(&self) -> bool;
}

/// Password in a private file (`obs.secret`, 0600 on Unix), for machines
/// without a usable OS secret store.
#[derive(Debug)]
pub struct FileSecretStore {
    path: PathBuf,
}

impl FileSecretStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let result = (|| {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

impl SecretStore for FileSecretStore {
    fn get(&self) -> Result<Option<String>, String> {
        match std::fs::read(&self.path) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| "the OBS password file is not valid UTF-8".to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("cannot read the OBS password file: {}", e.kind())),
        }
    }

    fn set(&self, password: Option<&str>) -> Result<(), String> {
        match password {
            Some(p) => write_private(&self.path, p.as_bytes())
                .map_err(|e| format!("cannot write the OBS password file: {}", e.kind())),
            None => match std::fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("cannot remove the OBS password file: {}", e.kind())),
            },
        }
    }

    fn is_fallback(&self) -> bool {
        true
    }
}

/// Volatile store (tests, or when nothing else is available).
#[derive(Default)]
pub struct MemorySecretStore {
    inner: Mutex<Option<String>>,
}

impl MemorySecretStore {
    pub fn new(password: Option<&str>) -> Self {
        Self {
            inner: Mutex::new(password.map(str::to_string)),
        }
    }
}

impl std::fmt::Debug for MemorySecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MemorySecretStore(***)")
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self) -> Result<Option<String>, String> {
        Ok(self.inner.lock().unwrap_or_else(|p| p.into_inner()).clone())
    }

    fn set(&self, password: Option<&str>) -> Result<(), String> {
        *self.inner.lock().unwrap_or_else(|p| p.into_inner()) = password.map(str::to_string);
        Ok(())
    }

    fn is_fallback(&self) -> bool {
        false
    }
}

pub struct ObsSettingsStore {
    path: Option<PathBuf>,
    inner: Mutex<ObsSettings>,
    events: broadcast::Sender<()>,
}

impl ObsSettingsStore {
    /// Loads `obs.json`, creating it with defaults if missing. A file that
    /// does not parse is reported as `Corrupt` and never overwritten.
    pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError> {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let settings: ObsSettings =
                    serde_json::from_slice(&bytes).map_err(|e| StoreError::Corrupt {
                        path: path.clone(),
                        reason: e.to_string(),
                    })?;
                Ok(Self::with(Some(path), settings))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let settings = ObsSettings::default();
                write_atomic(&path, &settings)?;
                Ok(Self::with(Some(path), settings))
            }
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    /// A store that never touches the disk (for tests).
    pub fn in_memory(settings: ObsSettings) -> Self {
        Self::with(None, settings)
    }

    fn with(path: Option<PathBuf>, settings: ObsSettings) -> Self {
        Self {
            path,
            inner: Mutex::new(settings),
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, ObsSettings> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn get(&self) -> ObsSettings {
        self.lock().clone()
    }

    /// Writes atomically, swaps in, then notifies subscribers (even when the
    /// value is unchanged, so callers can use it to force a reconnect after a
    /// password change). On error nothing changes.
    pub fn save(&self, settings: ObsSettings) -> Result<(), StoreError> {
        let mut guard = self.lock();
        if let Some(path) = &self.path {
            write_atomic(path, &settings)?;
        }
        *guard = settings;
        drop(guard);
        let _ = self.events.send(());
        Ok(())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }
}
