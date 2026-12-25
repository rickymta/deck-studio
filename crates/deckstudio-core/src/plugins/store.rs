//! Which plugins the user turned off (`plugins.json`). Everything else is on, and whether a plugin
//! is installed shows in its folder.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::devices::StoreError;
use crate::persist::write_atomic;

const FILE_VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    version: u32,
    off: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            off: BTreeSet::new(),
        }
    }
}

pub(super) struct Store {
    path: PathBuf,
    inner: Mutex<Settings>,
    /// Why the file could not be used. It is then left alone.
    problem: Option<String>,
}

impl Store {
    pub(super) fn load(path: PathBuf) -> Self {
        let (settings, problem) = match read(&path) {
            Ok(settings) => (settings, None),
            Err(e) => (Settings::default(), Some(e.to_string())),
        };
        Self {
            path,
            inner: Mutex::new(settings),
            problem,
        }
    }

    pub(super) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    fn lock(&self) -> MutexGuard<'_, Settings> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn is_on(&self, id: &str) -> bool {
        !self.lock().off.contains(id)
    }

    /// On any error nothing changes.
    pub(super) fn set(&self, id: &str, on: bool) -> Result<(), String> {
        let mut settings = self.lock();
        let mut next = settings.clone();
        let changed = if on {
            next.off.remove(id)
        } else {
            next.off.insert(id.to_owned())
        };
        if !changed {
            return Ok(());
        }
        if let Some(problem) = &self.problem {
            return Err(format!(
                "{problem}. Fix or delete the file and restart DeckStudio"
            ));
        }
        write_atomic(&self.path, &next).map_err(|e| e.to_string())?;
        *settings = next;
        Ok(())
    }
}

fn read(path: &PathBuf) -> Result<Settings, StoreError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(source) => {
            let path = path.clone();
            return Err(StoreError::Io { path, source });
        }
    };
    let corrupt = |reason: String| StoreError::Corrupt {
        path: path.clone(),
        reason,
    };
    let settings: Settings = serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
    if settings.version != FILE_VERSION {
        return Err(corrupt(format!("unknown version {}", settings.version)));
    }
    Ok(settings)
}
