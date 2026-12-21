//! Persistent store for the deck (`deck.json`): validated, atomic writes and a
//! change notification for live sessions.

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
    events: broadcast::Sender<()>,
}

impl DeckStore {
    /// Loads `deck.json`, creating it from the OS default deck if missing.
    /// A file that is unreadable JSON or fails validation is reported as
    /// `Corrupt` and never overwritten.
    pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError> {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let corrupt = |reason: String| StoreError::Corrupt {
                    path: path.clone(),
                    reason,
                };
                let deck: DeckConfig =
                    serde_json::from_str(&text).map_err(|e| corrupt(e.to_string()))?;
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
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, DeckConfig> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn get(&self) -> DeckConfig {
        self.lock().clone()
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
