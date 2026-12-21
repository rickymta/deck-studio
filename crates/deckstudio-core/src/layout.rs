//! Layout model: pages of buttons and the default page.

use std::collections::HashSet;

use thiserror::Error;

use crate::keys::{Chord, parse_chord};
pub use crate::protocol::ButtonMode;
use crate::protocol::{ButtonView, FaceView, LayoutMessage};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Hotkey(Chord),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonConfig {
    pub id: String,
    pub slot: u16,
    pub label: String,
    pub bg: String,
    pub fg: String,
    pub mode: ButtonMode,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub rows: u8,
    pub cols: u8,
    pub buttons: Vec<ButtonConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LayoutError {
    #[error("grid size {rows}x{cols} is outside 1..=8")]
    BadSize { rows: u8, cols: u8 },
    #[error("button `{id}` has a slot outside the grid")]
    SlotOutOfRange { id: String },
    #[error("duplicate button id `{id}`")]
    DuplicateId { id: String },
    #[error("duplicate slot {slot}")]
    DuplicateSlot { slot: u16 },
    #[error("button `{id}` uses hold mode but its action is not a hotkey")]
    HoldNeedsHotkey { id: String },
}

impl Page {
    pub fn validate(&self) -> Result<(), LayoutError> {
        let ok = |n: u8| (1..=8).contains(&n);
        if !ok(self.rows) || !ok(self.cols) {
            return Err(LayoutError::BadSize {
                rows: self.rows,
                cols: self.cols,
            });
        }
        let capacity = u16::from(self.rows) * u16::from(self.cols);
        let mut ids = HashSet::new();
        let mut slots = HashSet::new();
        for b in &self.buttons {
            if b.slot >= capacity {
                return Err(LayoutError::SlotOutOfRange { id: b.id.clone() });
            }
            if !ids.insert(b.id.as_str()) {
                return Err(LayoutError::DuplicateId { id: b.id.clone() });
            }
            if !slots.insert(b.slot) {
                return Err(LayoutError::DuplicateSlot { slot: b.slot });
            }
            if b.mode == ButtonMode::Hold && !matches!(b.action, Action::Hotkey(_)) {
                return Err(LayoutError::HoldNeedsHotkey { id: b.id.clone() });
            }
        }
        Ok(())
    }

    pub fn button(&self, id: &str) -> Option<&ButtonConfig> {
        self.buttons.iter().find(|b| b.id == id)
    }

    pub fn to_message(&self) -> LayoutMessage {
        LayoutMessage {
            page_id: self.id.clone(),
            rows: self.rows,
            cols: self.cols,
            buttons: self
                .buttons
                .iter()
                .map(|b| ButtonView {
                    id: b.id.clone(),
                    slot: b.slot,
                    label: b.label.clone(),
                    face: FaceView::None,
                    bg: b.bg.clone(),
                    fg: b.fg.clone(),
                    mode: b.mode,
                    on: false,
                    unavailable: false,
                })
                .collect(),
        }
    }
}

fn button(
    id: &str,
    slot: u16,
    label: &str,
    bg: &str,
    mode: ButtonMode,
    action: Action,
) -> ButtonConfig {
    ButtonConfig {
        id: id.into(),
        slot,
        label: label.into(),
        bg: bg.into(),
        fg: "#FFFFFF".into(),
        mode,
        action,
    }
}

fn hotkey(s: &str) -> Action {
    Action::Hotkey(parse_chord(s).expect("built-in chord is valid"))
}

pub fn default_page() -> Page {
    use ButtonMode::{Hold, Tap};
    Page {
        id: "main".into(),
        rows: 3,
        cols: 5,
        buttons: vec![
            button("copy", 0, "Copy", "#1F2937", Tap, hotkey("ctrl+c")),
            button("paste", 1, "Paste", "#1F2937", Tap, hotkey("ctrl+v")),
            button("undo", 2, "Undo", "#1F2937", Tap, hotkey("ctrl+z")),
            button("desktop", 3, "Desktop", "#1E3A8A", Tap, hotkey("meta+d")),
            button(
                "hello",
                4,
                "Hello",
                "#065F46",
                Tap,
                Action::Text("Xin chào từ DeckStudio".into()),
            ),
            button("ptt", 5, "Talk", "#B91C1C", Hold, hotkey("f13")),
        ],
    }
}
