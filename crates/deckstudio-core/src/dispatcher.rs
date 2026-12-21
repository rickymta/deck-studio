//! Turns button press/release events into input-backend, launcher and sound calls.

use std::collections::HashSet;
use std::sync::Arc;

use deckstudio_sound::{SoundPlayer, SoundStore};
use thiserror::Error;

use crate::deck::{ActionDef, ButtonDef, DeckConfig, PageOp};
use crate::deck_store::DeckStore;
use crate::input::{InputBackend, InputError};
use crate::keys::{Chord, Key, parse_chord};
pub use crate::launcher::{Launcher, SystemLauncher};
pub use crate::protocol::ButtonMode;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DispatchError {
    #[error("unknown button `{0}`")]
    UnknownButton(String),
    #[error(transparent)]
    Input(#[from] InputError),
    /// A media key could not be sent (e.g. unsupported on macOS).
    #[error("{0}")]
    Media(InputError),
    #[error("{0}")]
    Launch(String),
    #[error("{0}")]
    Sound(String),
}

/// What the session must do after a `release`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nav {
    Stay,
    /// The session now shows this page: send its layout.
    Goto(String),
}

/// Per-connection state: current page, pressed buttons and chords currently held down.
#[derive(Debug, Default)]
pub struct DeviceSession {
    /// Page this session shows. Empty or unknown means `home` (resolved on first use).
    pub page_id: String,
    pressed: HashSet<String>,
    /// Held chords in press order.
    held: Vec<(String, Chord)>,
}

impl DeviceSession {
    /// A session that starts on `home`.
    pub fn new(home: &str) -> Self {
        Self {
            page_id: home.to_owned(),
            ..Self::default()
        }
    }
}

pub struct Dispatcher {
    deck: Arc<DeckStore>,
    backend: Arc<dyn InputBackend>,
    launcher: Arc<dyn Launcher>,
    sounds: Arc<SoundPlayer>,
    sound_store: Arc<SoundStore>,
}

impl Dispatcher {
    pub fn new(
        deck: Arc<DeckStore>,
        backend: Arc<dyn InputBackend>,
        launcher: Arc<dyn Launcher>,
        sounds: Arc<SoundPlayer>,
        sound_store: Arc<SoundStore>,
    ) -> Self {
        Self {
            deck,
            backend,
            launcher,
            sounds,
            sound_store,
        }
    }

    /// Points the session at `home` when its page no longer exists; returns the deck snapshot.
    pub fn sync_page(&self, s: &mut DeviceSession) -> DeckConfig {
        let deck = self.deck.get();
        if deck.page(&s.page_id).is_none() {
            s.page_id.clone_from(&deck.home);
        }
        deck
    }

    /// Resolves the button for an event, or `None` when the event is for a page the
    /// session is no longer on (stale: ignored without error).
    fn target(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
    ) -> Result<Option<(DeckConfig, ButtonDef)>, DispatchError> {
        let deck = self.sync_page(s);
        if page_id.is_some_and(|p| p != s.page_id) {
            return Ok(None);
        }
        let button = deck
            .find_button(&s.page_id, button_id)
            .cloned()
            .ok_or_else(|| DispatchError::UnknownButton(button_id.to_owned()))?;
        Ok(Some((deck, button)))
    }

    pub fn press(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
    ) -> Result<(), DispatchError> {
        let Some((_, button)) = self.target(s, page_id, button_id)? else {
            return Ok(());
        };
        if !s.pressed.insert(button.id.clone()) {
            return Ok(());
        }
        if let (ButtonMode::Hold, ActionDef::Hotkey { chord }) = (button.mode, &button.action) {
            let chord = chord_of(chord)?;
            // Record before sending so a mid-chord failure still gets released.
            s.held.push((button.id.clone(), chord.clone()));
            for m in &chord.modifiers {
                self.backend.key_down(*m)?;
            }
            self.backend.key_down(chord.key)?;
        }
        Ok(())
    }

    pub fn release(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
    ) -> Result<Nav, DispatchError> {
        let Some((deck, button)) = self.target(s, page_id, button_id)? else {
            return Ok(Nav::Stay);
        };
        if !s.pressed.remove(&button.id) {
            return Ok(Nav::Stay);
        }
        match (button.mode, &button.action) {
            (ButtonMode::Hold, ActionDef::Hotkey { .. }) => {
                if let Some(i) = s.held.iter().position(|(id, _)| *id == button.id) {
                    let (_, chord) = s.held.remove(i);
                    self.release_chord(&chord)?;
                }
            }
            (_, ActionDef::Hotkey { chord }) => {
                let chord = chord_of(chord)?;
                self.press_chord(&chord)?;
                self.release_chord(&chord)?;
            }
            (_, ActionDef::Text { text }) => self.backend.type_text(text)?,
            (_, ActionDef::Launch { target, args }) => {
                self.launcher
                    .launch(target, args)
                    .map_err(DispatchError::Launch)?;
            }
            (_, ActionDef::Url { url }) => {
                self.launcher.open_url(url).map_err(DispatchError::Launch)?;
            }
            (_, ActionDef::Media { key }) => {
                self.backend.media(*key).map_err(DispatchError::Media)?;
            }
            (_, ActionDef::Sound { hash, volume }) => {
                let path = self
                    .sound_store
                    .path(hash)
                    .ok_or_else(|| DispatchError::Sound("the sound file is missing".into()))?;
                self.sounds
                    .toggle(&button.id, &path, *volume)
                    .map_err(|e| DispatchError::Sound(e.to_string()))?;
            }
            // Run by the OBS / system-audio backends once they are wired in.
            (_, ActionDef::Obs { .. } | ActionDef::System { .. }) => {}
            (_, ActionDef::Page { op, target }) => {
                let dest = match op {
                    PageOp::Goto | PageOp::Open => target.clone(),
                    PageOp::Back => deck.page(&s.page_id).and_then(|p| p.parent.clone()),
                };
                return Ok(match dest.filter(|d| deck.page(d).is_some()) {
                    Some(dest) => {
                        s.page_id.clone_from(&dest);
                        Nav::Goto(dest)
                    }
                    None => Nav::Stay,
                });
            }
        }
        Ok(Nav::Stay)
    }

    /// Drops a press that turned out to be a swipe: a tap button runs nothing, a hold button
    /// releases its key. Unknown, stale or idle buttons are ignored.
    pub fn cancel(&self, s: &mut DeviceSession, page_id: Option<&str>, button_id: &str) {
        let Ok(Some((_, button))) = self.target(s, page_id, button_id) else {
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

/// Deck files are validated on load and save, so a bad chord here is a bug; still no panic.
fn chord_of(text: &str) -> Result<Chord, InputError> {
    parse_chord(text).map_err(|e| InputError::Backend(format!("invalid hotkey `{text}`: {e}")))
}
