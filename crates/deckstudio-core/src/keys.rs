//! Keys and key chords (`"Ctrl+Shift+M"`).

use thiserror::Error;

/// A single key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Ctrl,
    Shift,
    Alt,
    Meta,
    Char(char),
    F(u8),
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

/// Modifiers held while `key` is pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: Vec<Key>,
    pub key: Key,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ChordError {
    #[error("invalid key chord {0:?}")]
    Invalid(String),
}

fn modifier(s: &str) -> Option<Key> {
    match s {
        "ctrl" | "control" => Some(Key::Ctrl),
        "shift" => Some(Key::Shift),
        "alt" => Some(Key::Alt),
        "meta" | "win" | "cmd" => Some(Key::Meta),
        _ => None,
    }
}

fn final_key(s: &str) -> Option<Key> {
    if let Some(m) = modifier(s) {
        return Some(m);
    }
    if let Some(n) = s.strip_prefix('f').and_then(|d| d.parse::<u8>().ok())
        && (1..=24).contains(&n)
        && s[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return Some(Key::F(n));
    }
    let named = match s {
        "enter" | "return" => Key::Enter,
        "esc" | "escape" => Key::Escape,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "grave" => Key::Char('`'),
        _ => {
            let mut chars = s.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) => Some(Key::Char(c)),
                _ => None,
            };
        }
    };
    Some(named)
}

/// Parses `"Ctrl+Shift+M"`-style text. Case-insensitive; whitespace around parts is ignored.
pub fn parse_chord(s: &str) -> Result<Chord, ChordError> {
    let err = || ChordError::Invalid(s.to_string());
    let lowered = s.to_lowercase();
    let parts: Vec<&str> = lowered.split('+').map(str::trim).collect();
    let (last, init) = parts.split_last().ok_or_else(err)?;

    let mut modifiers = Vec::with_capacity(init.len());
    for part in init {
        let m = modifier(part).ok_or_else(err)?;
        if modifiers.contains(&m) {
            return Err(err());
        }
        modifiers.push(m);
    }
    let key = final_key(last).ok_or_else(err)?;
    if modifiers.contains(&key) {
        return Err(err());
    }
    Ok(Chord { modifiers, key })
}
