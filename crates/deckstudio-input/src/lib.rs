//! Keyboard synthesis backend built on `enigo`.
//!
//! `Enigo` is neither `Send` nor `Sync` on every platform, and typing long text blocks. So
//! [`EnigoBackend`] owns a dedicated OS thread that holds the `Enigo` instance; trait calls
//! only enqueue a command, which keeps all key operations strictly ordered.

use std::sync::mpsc::{self, Sender};
use std::thread;

use deckstudio_core::input::{InputBackend, InputError};
use deckstudio_core::keys::Key;
use enigo::{Direction, Enigo, Keyboard, Settings};

/// Maps a DeckStudio key to the enigo key for the current OS.
///
/// Keys the current OS cannot produce (e.g. F21–F24 on macOS, F0, F25+) are `Unsupported`.
pub fn map_key(key: Key) -> Result<enigo::Key, InputError> {
    use enigo::Key as E;
    let mapped = match key {
        Key::Ctrl => E::Control,
        Key::Shift => E::Shift,
        Key::Alt => E::Alt,
        Key::Meta => E::Meta,
        Key::Char(c) => E::Unicode(c),
        Key::F(n) => return map_function_key(n).ok_or(InputError::Unsupported(key)),
        Key::Enter => E::Return,
        Key::Escape => E::Escape,
        Key::Tab => E::Tab,
        Key::Space => E::Space,
        Key::Backspace => E::Backspace,
        Key::Delete => E::Delete,
        Key::Up => E::UpArrow,
        Key::Down => E::DownArrow,
        Key::Left => E::LeftArrow,
        Key::Right => E::RightArrow,
        Key::Home => E::Home,
        Key::End => E::End,
        Key::PageUp => E::PageUp,
        Key::PageDown => E::PageDown,
    };
    Ok(mapped)
}

fn map_function_key(n: u8) -> Option<enigo::Key> {
    use enigo::Key as E;
    Some(match n {
        1 => E::F1,
        2 => E::F2,
        3 => E::F3,
        4 => E::F4,
        5 => E::F5,
        6 => E::F6,
        7 => E::F7,
        8 => E::F8,
        9 => E::F9,
        10 => E::F10,
        11 => E::F11,
        12 => E::F12,
        13 => E::F13,
        14 => E::F14,
        15 => E::F15,
        16 => E::F16,
        17 => E::F17,
        18 => E::F18,
        19 => E::F19,
        20 => E::F20,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        21 => E::F21,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        22 => E::F22,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        23 => E::F23,
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        24 => E::F24,
        _ => return None,
    })
}

enum Command {
    Key(enigo::Key, Direction),
    Text(String),
}

/// Real keyboard backend. Cheap to share; all calls are queued to one worker thread.
#[derive(Debug)]
pub struct EnigoBackend {
    tx: Sender<Command>,
}

impl EnigoBackend {
    pub fn new() -> Result<Self, InputError> {
        let (tx, rx) = mpsc::channel::<Command>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), InputError>>();
        thread::Builder::new()
            .name("deckstudio-input".into())
            .spawn(move || {
                let mut enigo = match Enigo::new(&Settings::default()) {
                    Ok(enigo) => {
                        let _ = ready_tx.send(Ok(()));
                        enigo
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(InputError::Backend(e.to_string())));
                        return;
                    }
                };
                // Ends when every sender is dropped.
                while let Ok(cmd) = rx.recv() {
                    let result = match cmd {
                        Command::Key(key, dir) => enigo.key(key, dir),
                        Command::Text(text) => enigo.text(&text),
                    };
                    if let Err(e) = result {
                        tracing::warn!("input synthesis failed: {e}");
                    }
                }
            })
            .map_err(|e| InputError::Backend(e.to_string()))?;
        ready_rx
            .recv()
            .map_err(|_| InputError::Backend("input thread exited during startup".into()))??;
        Ok(Self { tx })
    }

    fn send(&self, cmd: Command) -> Result<(), InputError> {
        self.tx
            .send(cmd)
            .map_err(|_| InputError::Backend("input thread has stopped".into()))
    }
}

impl InputBackend for EnigoBackend {
    fn key_down(&self, key: Key) -> Result<(), InputError> {
        self.send(Command::Key(map_key(key)?, Direction::Press))
    }

    fn key_up(&self, key: Key) -> Result<(), InputError> {
        self.send(Command::Key(map_key(key)?, Direction::Release))
    }

    fn type_text(&self, text: &str) -> Result<(), InputError> {
        self.send(Command::Text(text.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use deckstudio_core::keys::Key;

    use super::map_key;

    #[test]
    fn maps_keys() {
        assert_eq!(map_key(Key::Ctrl), Ok(enigo::Key::Control));
        assert_eq!(map_key(Key::Meta), Ok(enigo::Key::Meta));
        assert_eq!(map_key(Key::Char('c')), Ok(enigo::Key::Unicode('c')));
        assert_eq!(map_key(Key::F(13)), Ok(enigo::Key::F13));
        assert_eq!(map_key(Key::Enter), Ok(enigo::Key::Return));
        assert_eq!(map_key(Key::Escape), Ok(enigo::Key::Escape));
        assert_eq!(map_key(Key::PageUp), Ok(enigo::Key::PageUp));
        assert_eq!(map_key(Key::Left), Ok(enigo::Key::LeftArrow));
        assert!(map_key(Key::F(0)).is_err());
        assert!(map_key(Key::F(25)).is_err());
    }
}
