//! Persistent store for the deck (`deck.json`): validated, atomic writes and a
//! change notification for live sessions.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use thiserror::Error;
use tokio::sync::broadcast;

use crate::deck::{DeckConfig, DeckError, current_os, default_deck};
use crate::devices::StoreError;
use crate::persist::write_atomic;

const EVENT_CAPACITY: usize = 32;

#[derive(Debug, Error)]
pub enum DeckSaveError {
    #[error(transparent)]
    Invalid(DeckError),
    #[error(transparent)]
    Store(StoreError),
}

pub struct DeckStore {
    path: Option<PathBuf>,
    inner: Mutex<DeckConfig>,
    /// Built-in plugins that are off.
    off: Mutex<BTreeSet<&'static str>>,
    events: broadcast::Sender<()>,
}

impl DeckStore {
    /// Loads `deck.json`, creating it from the OS default deck if missing.
    /// A file that is not UTF-8 JSON or fails validation is reported as
    /// `Corrupt` and never overwritten.
    pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError> {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let corrupt = |reason: String| StoreError::Corrupt {
                    path: path.clone(),
                    reason,
                };
                let deck: DeckConfig =
                    serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
                deck.validate().map_err(|e| corrupt(e.to_string()))?;
                Ok(Self::with(Some(path), deck))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let deck = default_deck(current_os());
                write_atomic(&path, &deck)?;
                Ok(Self::with(Some(path), deck))
            }
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    /// A store that never touches the disk (for tests).
    pub fn in_memory(deck: DeckConfig) -> Self {
        Self::with(None, deck)
    }

    fn with(path: Option<PathBuf>, deck: DeckConfig) -> Self {
        Self {
            path,
            inner: Mutex::new(deck),
            off: Mutex::default(),
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, DeckConfig> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// What the user made.
    pub fn get(&self) -> DeckConfig {
        self.lock().clone()
    }

    /// What phones may use of it: nothing that belongs to a plugin that is off.
    pub fn visible(&self) -> DeckConfig {
        self.lock().without(&self.off())
    }

    fn off(&self) -> MutexGuard<'_, BTreeSet<&'static str>> {
        self.off.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Sets the plugins that are off; tells subscribers if that is a change. Nothing is written.
    pub fn set_off(&self, off: &BTreeSet<&'static str>) {
        let changed = {
            let mut now = self.off();
            let changed = *now != *off;
            now.clone_from(off);
            changed
        };
        if changed {
            let _ = self.events.send(()); // no receivers is fine
        }
    }

    /// Validates, writes atomically, swaps in, then notifies subscribers.
    /// On any error the stored deck and the file are unchanged.
    pub fn save(&self, deck: DeckConfig) -> Result<(), DeckSaveError> {
        deck.validate().map_err(DeckSaveError::Invalid)?;
        let mut guard = self.lock();
        if let Some(path) = &self.path {
            write_atomic(path, &deck).map_err(DeckSaveError::Store)?;
        }
        *guard = deck;
        drop(guard);
        let _ = self.events.send(()); // no receivers is fine
        Ok(())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }
}
