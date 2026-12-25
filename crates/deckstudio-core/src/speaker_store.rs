//! Settings of the phone speaker and browser listening (`phone-audio.json`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::crypto::{b64e, random_bytes};
use crate::devices::StoreError;
use crate::persist::write_atomic;

const FILE_VERSION: u32 = 1;
const FULL_VOLUME: u8 = 100;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    version: u32,
    #[serde(default)]
    browser_enabled: bool,
    /// The secret in the browser link; empty until browser listening is first turned on.
    #[serde(default)]
    browser_key: String,
    /// Percent by device id; a phone that is not listed plays at 100 %.
    #[serde(default)]
    volumes: BTreeMap<String, u8>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            browser_enabled: false,
            browser_key: String::new(),
            volumes: BTreeMap::new(),
        }
    }
}

pub struct SpeakerStore {
    path: Option<PathBuf>,
    inner: Mutex<Settings>,
    /// Held while the file is written, so that `inner` is not: every frame reads the volume.
    writing: Mutex<()>,
}

impl SpeakerStore {
    /// Reads `path`; a missing file means the defaults (browser listening off). A file that
    /// cannot be understood is reported and left as it is.
    pub fn load(path: PathBuf) -> Result<Self, StoreError> {
        let settings = match std::fs::read(&path) {
            Ok(bytes) => {
                let corrupt = |reason: String| StoreError::Corrupt {
                    path: path.clone(),
                    reason,
                };
                let s: Settings =
                    serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
                if s.version != FILE_VERSION {
                    return Err(corrupt(format!("unknown version {}", s.version)));
                }
                s
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(source) => return Err(StoreError::Io { path, source }),
        };
        Ok(Self {
            path: Some(path),
            inner: Mutex::new(settings),
            writing: Mutex::default(),
        })
    }

    /// The defaults, never written to disk.
    pub fn in_memory() -> Self {
        Self {
            path: None,
            inner: Mutex::new(Settings::default()),
            writing: Mutex::default(),
        }
    }

    pub fn volume(&self, device_id: &str) -> u8 {
        let volume = self.lock().volumes.get(device_id).copied();
        volume.unwrap_or(FULL_VOLUME).min(FULL_VOLUME)
    }

    pub fn set_volume(&self, device_id: &str, pct: u8) -> Result<(), StoreError> {
        self.change(|s| {
            if pct >= FULL_VOLUME {
                s.volumes.remove(device_id);
            } else {
                s.volumes.insert(device_id.to_owned(), pct);
            }
        })
    }

    pub fn forget_device(&self, device_id: &str) -> Result<(), StoreError> {
        self.set_volume(device_id, FULL_VOLUME)
    }

    /// The secret browsers must know, only while browser listening is on.
    pub fn browser_key(&self) -> Option<String> {
        let s = self.lock();
        (s.browser_enabled && !s.browser_key.is_empty()).then(|| s.browser_key.clone())
    }

    pub fn set_browser_enabled(&self, on: bool) -> Result<(), StoreError> {
        self.change(|s| {
            s.browser_enabled = on;
            if on && s.browser_key.is_empty() {
                s.browser_key = new_key();
            }
        })
    }

    pub fn new_browser_key(&self) -> Result<(), StoreError> {
        self.change(|s| s.browser_key = new_key())
    }

    /// Writes the file first: after an error nothing has changed.
    fn change(&self, f: impl FnOnce(&mut Settings)) -> Result<(), StoreError> {
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = self.lock().clone();
        f(&mut next);
        if let Some(path) = &self.path {
            write_atomic(path, &next)?;
        }
        *self.lock() = next;
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Settings> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn new_key() -> String {
    b64e(&random_bytes::<16>())
}
