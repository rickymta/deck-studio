//! Turns button press/release events into input-backend calls.

use std::collections::HashSet;
use std::sync::Arc;

use thiserror::Error;

use crate::input::{InputBackend, InputError};
use crate::keys::Chord;
use crate::layout::{Action, ButtonMode, Page};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DispatchError {
    #[error("unknown button `{0}`")]
    UnknownButton(String),
    #[error(transparent)]
    Input(#[from] InputError),
}

/// Per-connection state: pressed buttons and chords currently held down.
#[derive(Debug, Default)]
pub struct DeviceSession {
    pressed: HashSet<String>,
    /// Held chords in press order.
    held: Vec<(String, Chord)>,
}

pub struct Dispatcher {
    page: Arc<Page>,
    backend: Arc<dyn InputBackend>,
}

impl Dispatcher {
    pub fn new(page: Arc<Page>, backend: Arc<dyn InputBackend>) -> Self {
        Self { page, backend }
    }

    pub fn press(&self, s: &mut DeviceSession, button_id: &str) -> Result<(), DispatchError> {
        let button = self
            .page
            .button(button_id)
            .ok_or_else(|| DispatchError::UnknownButton(button_id.to_owned()))?;
        if !s.pressed.insert(button.id.clone()) {
            return Ok(());
        }
        if let (ButtonMode::Hold, Action::Hotkey(chord)) = (button.mode, &button.action) {
            // Record before sending so a mid-chord failure still gets released.
            s.held.push((button.id.clone(), chord.clone()));
            for m in &chord.modifiers {
                self.backend.key_down(*m)?;
            }
            self.backend.key_down(chord.key)?;
        }
        Ok(())
    }

    pub fn release(&self, s: &mut DeviceSession, button_id: &str) -> Result<(), DispatchError> {
        let button = self
            .page
            .button(button_id)
            .ok_or_else(|| DispatchError::UnknownButton(button_id.to_owned()))?;
        if !s.pressed.remove(&button.id) {
            return Ok(());
        }
        match (button.mode, &button.action) {
            (ButtonMode::Hold, Action::Hotkey(_)) => {
                if let Some(i) = s.held.iter().position(|(id, _)| *id == button.id) {
                    let (_, chord) = s.held.remove(i);
                    self.release_chord(&chord)?;
                }
            }
            (_, Action::Hotkey(chord)) => {
                for m in &chord.modifiers {
                    self.backend.key_down(*m)?;
                }
                self.backend.key_down(chord.key)?;
                self.release_chord(chord)?;
            }
            (_, Action::Text(text)) => self.backend.type_text(text)?,
        }
        Ok(())
    }

    /// Lets go of every held chord and forgets all pressed buttons (best effort).
    pub fn release_all(&self, s: &mut DeviceSession) {
        for (_, chord) in s.held.drain(..) {
            let _ = self.release_chord(&chord);
        }
        s.pressed.clear();
    }

    /// `key_up(key)` then modifiers in reverse order; keeps going past errors.
    fn release_chord(&self, chord: &Chord) -> Result<(), InputError> {
        let mut result = self.backend.key_up(chord.key);
        for m in chord.modifiers.iter().rev() {
            let r = self.backend.key_up(*m);
            if result.is_ok() {
                result = r;
            }
        }
        result
    }
}
