//! Turns button press/release events into input-backend calls.

use std::collections::HashSet;
use std::sync::Arc;

use thiserror::Error;

use crate::input::{InputBackend, InputError};
use crate::keys::{Chord, Key};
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
                self.press_chord(chord)?;
                self.release_chord(chord)?;
            }
            (_, Action::Text(text)) => self.backend.type_text(text)?,
        }
        Ok(())
    }

    /// Drops a press that turned out to be a swipe: a tap button runs nothing, a hold button
    /// releases its key. Unknown or idle buttons are ignored.
    pub fn cancel(&self, s: &mut DeviceSession, button_id: &str) {
        let Some(button) = self.page.button(button_id) else {
            return;
        };
        if !s.pressed.remove(&button.id) {
            return;
        }
        if let Some(i) = s.held.iter().position(|(id, _)| *id == button.id) {
            let (_, chord) = s.held.remove(i);
            if let Err(e) = self.release_chord(&chord) {
                tracing::warn!("cancel: releasing held chord for `{button_id}` failed: {e}");
            }
        }
    }

    /// Lets go of every held chord and forgets all pressed buttons (best effort).
    pub fn release_all(&self, s: &mut DeviceSession) {
        // Most recently pressed chord first. Modifiers shared by two held chords are not
        // reference-counted: releasing one chord releases the shared modifier (known limitation).
        for (_, chord) in s.held.drain(..).rev() {
            let _ = self.release_chord(&chord);
        }
        s.pressed.clear();
    }

    /// Presses modifiers then the key. If any `key_down` fails, keys already down are
    /// released in reverse order before the first error is returned.
    fn press_chord(&self, chord: &Chord) -> Result<(), InputError> {
        let mut down: Vec<Key> = Vec::with_capacity(chord.modifiers.len() + 1);
        for k in chord.modifiers.iter().copied().chain([chord.key]) {
            if let Err(e) = self.backend.key_down(k) {
                for d in down.into_iter().rev() {
                    let _ = self.backend.key_up(d);
                }
                return Err(e);
            }
            down.push(k);
        }
        Ok(())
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
