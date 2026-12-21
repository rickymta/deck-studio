//! Input backend abstraction and a recording backend for tests.

use std::sync::Mutex;

use thiserror::Error;

use crate::deck::MediaKey;
use crate::keys::Key;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InputError {
    #[error("key {0:?} is not supported by this backend")]
    Unsupported(Key),
    #[error("media key {0:?} is not supported on this system")]
    MediaUnsupported(MediaKey),
    #[error("input backend error: {0}")]
    Backend(String),
}

/// Synthesizes keyboard input on the host machine.
pub trait InputBackend: Send + Sync {
    fn key_down(&self, key: Key) -> Result<(), InputError>;
    fn key_up(&self, key: Key) -> Result<(), InputError>;
    fn type_text(&self, text: &str) -> Result<(), InputError>;
    /// Presses and releases a media/volume key. Systems that cannot (macOS)
    /// answer [`InputError::MediaUnsupported`].
    fn media(&self, key: MediaKey) -> Result<(), InputError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    Down(Key),
    Up(Key),
    Text(String),
    Media(MediaKey),
}

/// Backend that records every call instead of touching the keyboard.
#[derive(Debug, Default)]
pub struct RecordingBackend {
    events: Mutex<Vec<InputEvent>>,
}

impl RecordingBackend {
    pub fn events(&self) -> Vec<InputEvent> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn push(&self, event: InputEvent) {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(event);
    }
}

impl InputBackend for RecordingBackend {
    fn key_down(&self, key: Key) -> Result<(), InputError> {
        self.push(InputEvent::Down(key));
        Ok(())
    }

    fn key_up(&self, key: Key) -> Result<(), InputError> {
        self.push(InputEvent::Up(key));
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<(), InputError> {
        self.push(InputEvent::Text(text.to_owned()));
        Ok(())
    }

    fn media(&self, key: MediaKey) -> Result<(), InputError> {
        self.push(InputEvent::Media(key));
        Ok(())
    }
}
