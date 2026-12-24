//! Persistent store for the widget pages (`panel.json`): validated, atomic
//! writes and a change notification for live sessions.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use thiserror::Error;
use tokio::sync::broadcast;

use crate::devices::StoreError;
use crate::panel::{PanelConfig, PanelError};
use crate::persist::write_atomic;

const EVENT_CAPACITY: usize = 32;

#[derive(Debug, Error)]
pub enum PanelSaveError {
    #[error(transparent)]
    Invalid(PanelError),
    #[error(transparent)]
    Store(StoreError),
}

pub struct PanelStore {
    path: Option<PathBuf>,
    inner: Mutex<PanelConfig>,
    events: broadcast::Sender<()>,
}

impl PanelStore {
    /// Loads `panel.json`, creating it from `first_run` if missing.
    /// A file that is not UTF-8 JSON or fails validation is reported as
    /// `Corrupt` and never overwritten.
    pub fn load_or_create(
        path: PathBuf,
        first_run: impl FnOnce() -> PanelConfig,
    ) -> Result<Self, StoreError> {
        let corrupt = |reason: String| StoreError::Corrupt {
            path: path.clone(),
            reason,
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                let panel: PanelConfig =
                    serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
                panel.validate().map_err(|e| corrupt(e.to_string()))?;
                Ok(Self::with(Some(path), panel))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let panel = first_run();
                panel.validate().map_err(|e| corrupt(e.to_string()))?;
                write_atomic(&path, &panel)?;
                Ok(Self::with(Some(path), panel))
            }
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    /// A store that never touches the disk (for tests).
    pub fn in_memory(panel: PanelConfig) -> Self {
        Self::with(None, panel)
    }

    fn with(path: Option<PathBuf>, panel: PanelConfig) -> Self {
        Self {
            path,
            inner: Mutex::new(panel),
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, PanelConfig> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn get(&self) -> PanelConfig {
        self.lock().clone()
    }

    /// Validates, writes atomically, swaps in, then notifies subscribers.
    /// On any error the stored panel and the file are unchanged.
    pub fn save(&self, panel: PanelConfig) -> Result<(), PanelSaveError> {
        panel.validate().map_err(PanelSaveError::Invalid)?;
        let mut guard = self.lock();
        if let Some(path) = &self.path {
            write_atomic(path, &panel).map_err(PanelSaveError::Store)?;
        }
        *guard = panel;
        drop(guard);
        let _ = self.events.send(()); // no receivers is fine
        Ok(())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }

    /// True when an enabled page holds a widget of wire type `type_name`.
    pub fn uses(&self, type_name: &str) -> bool {
        self.lock()
            .pages
            .iter()
            .filter(|page| page.enabled)
            .flat_map(|page| &page.widgets)
            .any(|widget| widget.kind.type_name() == type_name)
    }
}
