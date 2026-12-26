//! Deck model: multi-page, folder-aware button configuration (`deck.json`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::keys::parse_chord;
use crate::live::{LiveSnapshot, live_view};
use crate::plugins;
use crate::presets::{Preset, SystemResolver, presets_where};
use crate::protocol::{
    ButtonMode, ButtonState, ButtonView, FaceView, LayoutMessage, ServerMessage,
};

/// Id of the virtual Back button the agent adds on folder pages.
pub const BACK_ID: &str = "__back";
const BACK_BG: &str = "#374151";
const GLYPH_MAX: usize = 4;
/// Hard cap on the raw glyph string, so a ZWJ chain cannot smuggle in a long text.
const GLYPH_MAX_CHARS: usize = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckConfig {
    pub version: u32,
    pub home: String,
    pub pages: Vec<PageConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageConfig {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub rows: u8,
    pub cols: u8,
    pub buttons: Vec<ButtonDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonDef {
    pub id: String,
    pub slot: u16,
    pub label: String,
    pub face: Face,
    pub bg: String,
    pub fg: String,
    pub mode: ButtonMode,
    pub action: ActionDef,
    /// Live-state appearance; `null` (or absent) on buttons without a state.
    #[serde(default)]
    pub state: Option<StateDef>,
}

/// How a button looks while its live state is on, and (optionally) which state
/// source drives it instead of the one implied by its action.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateDef {
    /// Explicit state source: `obs.recording`, `obs.streaming`,
    /// `obs.sourceMuted:<name>` or `obs.scene:<name>`.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub on_face: Option<Face>,
    /// `#RRGGBB`.
    #[serde(default)]
    pub on_bg: Option<String>,
    #[serde(default)]
    pub on_label: Option<String>,
}

/// A parsed `state.source`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateSource {
    Recording,
    Streaming,
    SourceMuted(String),
    Scene(String),
}

/// Parses an explicit `state.source`. The name of `sourceMuted`/`scene` is
/// everything after the FIRST `:`, so it may itself contain `:`.
pub fn parse_state_source(s: &str) -> Result<StateSource, DeckError> {
    let bad = || DeckError::BadStateSource {
        button: String::new(),
        value: s.to_string(),
    };
    match s {
        "obs.recording" => Ok(StateSource::Recording),
        "obs.streaming" => Ok(StateSource::Streaming),
        _ => {
            let (kind, name) = s.split_once(':').ok_or_else(bad)?;
            if name.is_empty() {
                return Err(bad());
            }
            match kind {
                "obs.sourceMuted" => Ok(StateSource::SourceMuted(name.to_string())),
                "obs.scene" => Ok(StateSource::Scene(name.to_string())),
                _ => Err(bad()),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Face {
    None,
    Image { hash: String },
    Glyph { text: String },
    Builtin { name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKey {
    PlayPause,
    Next,
    Prev,
    Mute,
    VolUp,
    VolDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PageOp {
    Goto,
    Open,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ObsOp {
    SetScene,
    ToggleRecord,
    ToggleStream,
    ToggleMute,
    ToggleSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemOp {
    Volume,
    Mute,
    MicMute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerOp {
    Sleep,
    Restart,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    Cpu,
    Ram,
    Gpu,
    Net,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrightnessOp {
    Up,
    Down,
}

/// Hex SHA-256 of the canonical JSON `[program, args, cwd]` (`cwd` is `null`
/// when absent). A `command` button runs only when its stored `confirmed`
/// equals this, so any edit to program, args or cwd needs a new confirmation.
pub fn command_hash(program: &str, args: &[String], cwd: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    let canon = serde_json::to_string(&(program, args, cwd)).unwrap_or_default();
    Sha256::digest(canon.as_bytes())
        .iter()
        .fold(String::with_capacity(64), |mut out, b| {
            use std::fmt::Write;
            let _ = write!(out, "{b:02x}");
            out
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ActionDef {
    Hotkey {
        chord: String,
    },
    Text {
        text: String,
    },
    Launch {
        target: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Url {
        url: String,
    },
    Media {
        key: MediaKey,
    },
    Sound {
        hash: String,
        volume: u8,
    },
    Page {
        op: PageOp,
        #[serde(default)]
        target: Option<String>,
    },
    Obs {
        op: ObsOp,
        #[serde(default)]
        scene: Option<String>,
        #[serde(default)]
        source: Option<String>,
    },
    System {
        op: SystemOp,
    },
    Command {
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        /// [`command_hash`] the user confirmed; the command is blocked at run time unless it matches.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirmed: Option<String>,
    },
    Power {
        op: PowerOp,
    },
    Monitor {
        metric: Metric,
    },
    Timer {
        minutes: u16,
    },
    Brightness {
        op: BrightnessOp,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeckError {
    #[error("unsupported deck version {0} (expected 1)")]
    BadVersion(u32),
    #[error("deck has no pages")]
    NoPages,
    #[error("home page `{0}` does not exist")]
    MissingHome(String),
    #[error("home page `{0}` must not be a folder")]
    HomeIsFolder(String),
    #[error("duplicate page id `{0}`")]
    DuplicatePage(String),
    #[error("page `{page}`: grid {rows}x{cols} is outside 1..=8")]
    BadGrid { page: String, rows: u8, cols: u8 },
    #[error("page `{page}`: parent `{parent}` does not exist")]
    MissingParent { page: String, parent: String },
    #[error("page `{0}` is part of a parent cycle")]
    Cycle(String),
    #[error("page `{page}`: button `{button}` slot {slot} is outside the grid")]
    SlotOutOfRange {
        page: String,
        button: String,
        slot: u16,
    },
    #[error("page `{page}`: slot {slot} is used by more than one button")]
    DuplicateSlot { page: String, slot: u16 },
    #[error("page `{page}`: slot 0 is reserved for the Back button (button `{button}`)")]
    SlotZeroReserved { page: String, button: String },
    #[error("duplicate button id `{0}`")]
    DuplicateButton(String),
    #[error("button id `{0}` is reserved")]
    ReservedId(String),
    #[error("button `{0}`: hold mode requires a hotkey action")]
    HoldNeedsHotkey(String),
    #[error("button `{button}`: invalid hotkey `{chord}`: {reason}")]
    BadChord {
        button: String,
        chord: String,
        reason: String,
    },
    #[error("button `{button}`: URL `{url}` is not allowed: {reason}")]
    BadUrl {
        button: String,
        url: String,
        reason: &'static str,
    },
    #[error("button `{0}`: launch target is empty")]
    EmptyLaunch(String),
    #[error("button `{button}`: the icon text is not allowed: {reason}")]
    BadGlyph {
        button: String,
        reason: &'static str,
    },
    #[error("button `{button}`: sound volume {volume} is above 100")]
    BadVolume { button: String, volume: u8 },
    #[error("button `{button}`: page action needs a target")]
    PageTargetRequired { button: String },
    #[error("button `{button}`: `back` must not have a target")]
    BackHasTarget { button: String },
    #[error("button `{button}`: target page `{target}` does not exist")]
    MissingTarget { button: String, target: String },
    #[error("button `{button}`: `open` target `{target}` is not a folder")]
    OpenNeedsFolder { button: String, target: String },
    #[error("button `{0}`: slider mode requires the system volume action")]
    SliderNeedsVolume(String),
    #[error("button `{0}`: a power action requires confirm mode")]
    PowerNeedsConfirm(String),
    #[error("button `{0}`: confirm mode requires a power action")]
    ConfirmNeedsPower(String),
    #[error("button `{0}`: record a shortcut first")]
    EmptyChord(String),
    #[error("button `{0}`: command program is empty")]
    EmptyCommand(String),
    #[error("button `{0}`: choose a folder first")]
    EmptyCwd(String),
    #[error("button `{button}`: timer minutes {minutes} must be 1 to 180")]
    BadTimer { button: String, minutes: u16 },
    #[error("button `{0}`: the system volume action requires slider mode")]
    VolumeNeedsSlider(String),
    #[error("button `{button}`: OBS action needs `{field}`")]
    ObsMissingField { button: String, field: &'static str },
    #[error("button `{button}`: state source `{value}` is not valid")]
    BadStateSource { button: String, value: String },
    #[error("button `{0}`: a slider button cannot have a state source")]
    SliderHasStateSource(String),
    #[error("button `{0}`: a system button has its own state and cannot have a state source")]
    SystemHasStateSource(String),
    #[error("button `{button}`: state color `{color}` must look like #RRGGBB")]
    BadStateColor { button: String, color: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    MacOs,
    Linux,
}

pub fn current_os() -> TargetOs {
    if cfg!(target_os = "windows") {
        TargetOs::Windows
    } else if cfg!(target_os = "macos") {
        TargetOs::MacOs
    } else {
        TargetOs::Linux
    }
}

/// Counts user-visible symbols: one per `char`, except that variation
/// selectors, skin-tone modifiers, combining marks and characters joined by a
/// zero-width joiner attach to the previous symbol, and a pair of regional
/// indicators (a flag) counts once. Good enough for emoji; not full grapheme
/// segmentation.
fn glyph_len(s: &str) -> usize {
    let mut count = 0;
    let mut joined = false;
    let mut pending_flag = false;
    for c in s.chars() {
        let attaches = matches!(c,
            '\u{FE0E}' | '\u{FE0F}' | '\u{E0020}'..='\u{E007F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{0300}'..='\u{036F}' | '\u{20E3}');
        if c == '\u{200D}' {
            joined = true;
            continue;
        }
        if attaches || joined {
            joined = false;
            continue;
        }
        if ('\u{1F1E6}'..='\u{1F1FF}').contains(&c) {
            if pending_flag {
                pending_flag = false;
                continue;
            }
            pending_flag = true;
        } else {
            pending_flag = false;
        }
        count += 1;
    }
    count
}

/// Unicode general category Cf (format characters): invisible, so they can
/// disguise a URL or pad a glyph. Hand-listed (std has no category lookup).
fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F
        | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Glyph text may contain ZWJ and emoji tag sequences (England/Scotland/Wales flags:
/// U+1F3F4, tag characters U+E0020..=U+E007E, cancel tag U+E007F); any other Cf is rejected.
fn glyph_format_ok(text: &str) -> bool {
    let mut in_tags = false; // inside `1F3F4 tag+`, waiting for the cancel tag
    let mut prev = '\0';
    for c in text.chars() {
        match c {
            '\u{E0020}'..='\u{E007E}' => {
                if !(in_tags || prev == '\u{1F3F4}') {
                    return false;
                }
                in_tags = true;
            }
            '\u{E007F}' => {
                if !in_tags {
                    return false;
                }
                in_tags = false;
            }
            _ => {
                if in_tags || (c != '\u{200D}' && is_format_char(c)) {
                    return false;
                }
            }
        }
        prev = c;
    }
    !in_tags
}

/// Strict `http(s)` URL check on the stored string: no whitespace, control or
/// invisible format characters anywhere (nothing is trimmed), and a non-empty
/// host (after dropping `userinfo@` and `:port`) right after the scheme.
/// Returns what is wrong, for the error message.
pub fn check_http_url(url: &str) -> Result<(), &'static str> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("it contains whitespace or control characters");
    }
    if url.chars().any(is_format_char) {
        return Err("it contains invisible formatting characters");
    }
    let lower = url.to_ascii_lowercase();
    let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return Err("only http:// and https:// addresses can be opened");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return Err("it has no host name");
    }
    Ok(())
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
}

fn face_view(face: &Face, icon_hash: &dyn Fn(&Face) -> Option<String>) -> FaceView {
    match face {
        Face::None => FaceView::None,
        Face::Glyph { text } => FaceView::Glyph { text: text.clone() },
        Face::Image { hash } => FaceView::Image { hash: hash.clone() },
        face @ Face::Builtin { .. } => {
            icon_hash(face).map_or(FaceView::None, |hash| FaceView::Image { hash })
        }
    }
}

fn back_button() -> &'static ButtonDef {
    static BACK: OnceLock<ButtonDef> = OnceLock::new();
    BACK.get_or_init(|| ButtonDef {
        id: BACK_ID.into(),
        slot: 0,
        label: "Back".into(),
        face: Face::Builtin {
            name: "back".into(),
        },
        bg: BACK_BG.into(),
        fg: "#E8ECF4".into(),
        mode: ButtonMode::Tap,
        action: ActionDef::Page {
            op: PageOp::Back,
            target: None,
        },
        state: None,
    })
}

impl ActionDef {
    /// Id of the plugin it belongs to; phones do not get its buttons while that is off.
    pub fn plugin(&self) -> Option<&'static str> {
        match self {
            Self::Obs { .. } => Some(plugins::OBS),
            Self::Monitor { .. } => Some(plugins::HARDWARE),
            _ => None,
        }
    }
}

impl DeckConfig {
    /// A copy without the buttons of the plugins in `off`.
    pub fn without(&self, off: &BTreeSet<&'static str>) -> Self {
        let mut deck = self.clone();
        for page in &mut deck.pages {
            page.buttons
                .retain(|b| !b.action.plugin().is_some_and(|p| off.contains(p)));
        }
        deck
    }

    pub fn page(&self, id: &str) -> Option<&PageConfig> {
        self.pages.iter().find(|p| p.id == id)
    }

    /// Finds a button on a page, including the virtual Back button on folders.
    pub fn find_button(&self, page_id: &str, button_id: &str) -> Option<&ButtonDef> {
        let page = self.page(page_id)?;
        if page.parent.is_some() && button_id == BACK_ID {
            return Some(back_button());
        }
        page.buttons.iter().find(|b| b.id == button_id)
    }

    pub fn validate(&self) -> Result<(), DeckError> {
        if self.version != 1 {
            return Err(DeckError::BadVersion(self.version));
        }
        if self.pages.is_empty() {
            return Err(DeckError::NoPages);
        }
        let mut pages: HashMap<&str, &PageConfig> = HashMap::new();
        for p in &self.pages {
            if pages.insert(p.id.as_str(), p).is_some() {
                return Err(DeckError::DuplicatePage(p.id.clone()));
            }
        }
        match pages.get(self.home.as_str()) {
            None => return Err(DeckError::MissingHome(self.home.clone())),
            Some(home) if home.parent.is_some() => {
                return Err(DeckError::HomeIsFolder(self.home.clone()));
            }
            Some(_) => {}
        }
        for p in &self.pages {
            if let Some(parent) = &p.parent
                && !pages.contains_key(parent.as_str())
            {
                return Err(DeckError::MissingParent {
                    page: p.id.clone(),
                    parent: parent.clone(),
                });
            }
        }
        for p in &self.pages {
            let mut cur = p;
            for _ in 0..=self.pages.len() {
                match cur.parent.as_deref().and_then(|id| pages.get(id)) {
                    Some(next) => cur = next,
                    None => break,
                }
                if cur.id == p.id {
                    return Err(DeckError::Cycle(p.id.clone()));
                }
            }
            if cur.parent.is_some() {
                // Loop ran out without reaching a root: a cycle not through `p`.
                return Err(DeckError::Cycle(p.id.clone()));
            }
        }
        let mut ids = HashSet::new();
        for p in &self.pages {
            Self::validate_page(p, &pages, &mut ids)?;
        }
        Ok(())
    }

    fn validate_page<'a>(
        p: &'a PageConfig,
        pages: &HashMap<&str, &PageConfig>,
        ids: &mut HashSet<&'a str>,
    ) -> Result<(), DeckError> {
        let ok = |n: u8| (1..=8).contains(&n);
        if !ok(p.rows) || !ok(p.cols) {
            return Err(DeckError::BadGrid {
                page: p.id.clone(),
                rows: p.rows,
                cols: p.cols,
            });
        }
        let capacity = u16::from(p.rows) * u16::from(p.cols);
        let mut slots = HashSet::new();
        for b in &p.buttons {
            if b.id == BACK_ID {
                return Err(DeckError::ReservedId(b.id.clone()));
            }
            if !ids.insert(b.id.as_str()) {
                return Err(DeckError::DuplicateButton(b.id.clone()));
            }
            if b.slot >= capacity {
                return Err(DeckError::SlotOutOfRange {
                    page: p.id.clone(),
                    button: b.id.clone(),
                    slot: b.slot,
                });
            }
            if p.parent.is_some() && b.slot == 0 {
                return Err(DeckError::SlotZeroReserved {
                    page: p.id.clone(),
                    button: b.id.clone(),
                });
            }
            if !slots.insert(b.slot) {
                return Err(DeckError::DuplicateSlot {
                    page: p.id.clone(),
                    slot: b.slot,
                });
            }
            if b.mode == ButtonMode::Hold && !matches!(b.action, ActionDef::Hotkey { .. }) {
                return Err(DeckError::HoldNeedsHotkey(b.id.clone()));
            }
            Self::validate_face(&b.id, &b.face)?;
            Self::validate_mode_and_state(b)?;
            Self::validate_action(b, pages)?;
        }
        Ok(())
    }

    fn validate_face(button: &str, face: &Face) -> Result<(), DeckError> {
        if let Face::Glyph { text } = face {
            let n = glyph_len(text);
            // ZWJ and flag tag sequences are Cf but legitimate in emoji; other Cf is not.
            if !glyph_format_ok(text) {
                return Err(DeckError::BadGlyph {
                    button: button.to_string(),
                    reason: "it contains invisible formatting characters",
                });
            }
            if !(1..=GLYPH_MAX).contains(&n) {
                return Err(DeckError::BadGlyph {
                    button: button.to_string(),
                    reason: "it must be 1 to 4 characters",
                });
            }
            if text.chars().count() > GLYPH_MAX_CHARS {
                return Err(DeckError::BadGlyph {
                    button: button.to_string(),
                    reason: "it is too long",
                });
            }
        }
        Ok(())
    }

    fn validate_mode_and_state(b: &ButtonDef) -> Result<(), DeckError> {
        let is_volume = matches!(
            b.action,
            ActionDef::System {
                op: SystemOp::Volume
            }
        );
        if b.mode == ButtonMode::Slider && !is_volume {
            return Err(DeckError::SliderNeedsVolume(b.id.clone()));
        }
        if is_volume && b.mode != ButtonMode::Slider {
            return Err(DeckError::VolumeNeedsSlider(b.id.clone()));
        }
        let is_power = matches!(b.action, ActionDef::Power { .. });
        if is_power && b.mode != ButtonMode::Confirm {
            return Err(DeckError::PowerNeedsConfirm(b.id.clone()));
        }
        if b.mode == ButtonMode::Confirm && !is_power {
            return Err(DeckError::ConfirmNeedsPower(b.id.clone()));
        }
        if let Some(st) = &b.state {
            if let Some(src) = &st.source {
                if b.mode == ButtonMode::Slider {
                    return Err(DeckError::SliderHasStateSource(b.id.clone()));
                }
                if matches!(b.action, ActionDef::System { .. }) {
                    return Err(DeckError::SystemHasStateSource(b.id.clone()));
                }
                parse_state_source(src).map_err(|_| DeckError::BadStateSource {
                    button: b.id.clone(),
                    value: src.clone(),
                })?;
            }
            if let Some(face) = &st.on_face {
                Self::validate_face(&b.id, face)?;
            }
            if let Some(color) = &st.on_bg
                && !is_hex_color(color)
            {
                return Err(DeckError::BadStateColor {
                    button: b.id.clone(),
                    color: color.clone(),
                });
            }
        }
        Ok(())
    }

    fn validate_action(b: &ButtonDef, pages: &HashMap<&str, &PageConfig>) -> Result<(), DeckError> {
        match &b.action {
            ActionDef::Hotkey { chord } => {
                if chord.trim().is_empty() {
                    return Err(DeckError::EmptyChord(b.id.clone()));
                }
                parse_chord(chord).map_err(|e| DeckError::BadChord {
                    button: b.id.clone(),
                    chord: chord.clone(),
                    reason: e.to_string(),
                })?;
            }
            ActionDef::Url { url } => {
                if let Err(reason) = check_http_url(url) {
                    return Err(DeckError::BadUrl {
                        button: b.id.clone(),
                        url: url.clone(),
                        reason,
                    });
                }
            }
            ActionDef::Launch { target, .. } if target.trim().is_empty() => {
                return Err(DeckError::EmptyLaunch(b.id.clone()));
            }
            ActionDef::Command { program, cwd, .. } => {
                if program.trim().is_empty() {
                    return Err(DeckError::EmptyCommand(b.id.clone()));
                }
                if cwd.as_deref().is_some_and(|c| c.trim().is_empty()) {
                    return Err(DeckError::EmptyCwd(b.id.clone()));
                }
            }
            ActionDef::Timer { minutes } if !(1..=180).contains(minutes) => {
                return Err(DeckError::BadTimer {
                    button: b.id.clone(),
                    minutes: *minutes,
                });
            }
            ActionDef::Sound { volume, .. } if *volume > 100 => {
                return Err(DeckError::BadVolume {
                    button: b.id.clone(),
                    volume: *volume,
                });
            }
            ActionDef::Page {
                op: PageOp::Back,
                target: Some(_),
            } => {
                return Err(DeckError::BackHasTarget {
                    button: b.id.clone(),
                });
            }
            ActionDef::Page {
                op: op @ (PageOp::Goto | PageOp::Open),
                target,
            } => {
                let Some(target) = target else {
                    return Err(DeckError::PageTargetRequired {
                        button: b.id.clone(),
                    });
                };
                let Some(dest) = pages.get(target.as_str()) else {
                    return Err(DeckError::MissingTarget {
                        button: b.id.clone(),
                        target: target.clone(),
                    });
                };
                if *op == PageOp::Open && dest.parent.is_none() {
                    return Err(DeckError::OpenNeedsFolder {
                        button: b.id.clone(),
                        target: target.clone(),
                    });
                }
            }
            ActionDef::Obs { op, scene, source } => {
                let present = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.is_empty());
                let missing = |field| DeckError::ObsMissingField {
                    button: b.id.clone(),
                    field,
                };
                let (needs_scene, needs_source) = match op {
                    ObsOp::SetScene => (true, false),
                    ObsOp::ToggleRecord | ObsOp::ToggleStream => (false, false),
                    ObsOp::ToggleMute => (false, true),
                    ObsOp::ToggleSource => (true, true),
                };
                if needs_scene && !present(scene) {
                    return Err(missing("scene"));
                }
                if needs_source && !present(source) {
                    return Err(missing("source"));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Builds the wire layout for a page (falls back to home for an unknown
    /// id). `icon_hash` maps a face to the hash the phone should fetch;
    /// `Builtin` faces go through it too and become `image {hash}`.
    pub fn to_layout(
        &self,
        page_id: &str,
        icon_hash: &dyn Fn(&Face) -> Option<String>,
        live: &LiveSnapshot,
    ) -> LayoutMessage {
        let Some(page) = self.page(page_id).or_else(|| self.page(&self.home)) else {
            return LayoutMessage {
                root: None,
                page_id: page_id.to_string(),
                rows: 1,
                cols: 1,
                buttons: Vec::new(),
            };
        };
        let view = |b: &ButtonDef| {
            let lv = live_view(b, live);
            ButtonView {
                id: b.id.clone(),
                slot: b.slot,
                label: lv.label.unwrap_or_else(|| b.label.clone()),
                face: face_view(lv.face.as_ref().unwrap_or(&b.face), icon_hash),
                bg: lv.bg.unwrap_or_else(|| b.bg.clone()),
                fg: b.fg.clone(),
                mode: b.mode,
                on: lv.on,
                unavailable: lv.unavailable,
                level: lv.level,
            }
        };
        let mut buttons: Vec<ButtonView> = Vec::with_capacity(page.buttons.len() + 1);
        if page.parent.is_some() {
            buttons.push(view(back_button()));
        }
        buttons.extend(page.buttons.iter().map(view));
        LayoutMessage {
            root: None,
            page_id: page.id.clone(),
            rows: page.rows,
            cols: page.cols,
            buttons,
        }
    }

    /// The `state` message for a page: only the buttons whose [`LiveView`]
    /// differs between `old` and `new`, or `None` when nothing changed. A
    /// button with on-state appearance carries it while on and its base
    /// face/color/label again when it turns off.
    pub fn state_message(
        &self,
        page_id: &str,
        icon_hash: &dyn Fn(&Face) -> Option<String>,
        old: &LiveSnapshot,
        new: &LiveSnapshot,
    ) -> Option<ServerMessage> {
        let page = self.page(page_id).or_else(|| self.page(&self.home))?;
        let buttons: Vec<ButtonState> = page
            .buttons
            .iter()
            .filter_map(|b| {
                let (before, after) = (live_view(b, old), live_view(b, new));
                if before == after {
                    return None;
                }
                let st = b.state.as_ref();
                let face = match (&after.face, st.and_then(|s| s.on_face.as_ref())) {
                    (Some(f), _) => Some(face_view(f, icon_hash)),
                    (None, Some(_)) => Some(face_view(&b.face, icon_hash)),
                    (None, None) => None,
                };
                let bg = after
                    .bg
                    .or_else(|| st.and_then(|s| s.on_bg.as_ref()).map(|_| b.bg.clone()));
                // Back to the base label when a live/on label goes away.
                let label = after.label.or_else(|| {
                    (before.label.is_some() || st.is_some_and(|s| s.on_label.is_some()))
                        .then(|| b.label.clone())
                });
                Some(ButtonState {
                    id: b.id.clone(),
                    on: after.on,
                    unavailable: after.unavailable,
                    level: after.level,
                    face,
                    bg,
                    label,
                })
            })
            .collect();
        (!buttons.is_empty()).then_some(ServerMessage::State { buttons })
    }

    /// Hashes of user-imported images (builtin faces excluded).
    pub fn image_hashes(&self) -> HashSet<String> {
        self.pages
            .iter()
            .flat_map(|p| &p.buttons)
            .flat_map(|b| {
                let on_face = b.state.as_ref().and_then(|s| s.on_face.as_ref());
                [Some(&b.face), on_face]
            })
            .filter_map(|f| match f? {
                Face::Image { hash } => Some(hash.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn sound_hashes(&self) -> HashSet<String> {
        self.pages
            .iter()
            .flat_map(|p| &p.buttons)
            .filter_map(|b| match &b.action {
                ActionDef::Sound { hash, .. } => Some(hash.clone()),
                _ => None,
            })
            .collect()
    }
}

fn default_button(
    id: &str,
    slot: u16,
    label: &str,
    icon: &str,
    bg: &str,
    mode: ButtonMode,
    action: ActionDef,
) -> ButtonDef {
    ButtonDef {
        id: id.into(),
        slot,
        label: label.into(),
        face: Face::Builtin { name: icon.into() },
        bg: bg.into(),
        fg: "#FFFFFF".into(),
        mode,
        action,
        state: None,
    }
}

/// Bottom row of both preset pages: (preset, label).
const SOUND_ROW: [(&str, &str); 6] = [
    ("system-volume", "Volume"),
    ("volume-down", "Vol -"),
    ("volume-up", "Vol +"),
    ("system-mute", "Mute"),
    ("play-pause", "Play/Pause"),
    ("next", "Next"),
];

/// Everyday shortcuts, then a video call (Teams; the first button mutes the microphone of the
/// computer, so it works in every app).
const OFFICE_ROWS: [[(&str, &str); 6]; 3] = [
    [
        ("copy", "Copy"),
        ("paste", "Paste"),
        ("undo", "Undo"),
        ("redo", "Redo"),
        ("save", "Save"),
        ("find", "Find"),
    ],
    [
        ("screenshot", "Screenshot"),
        ("show-desktop", "Desktop"),
        ("switch-window", "Switch"),
        ("open-browser", "Browser"),
        ("open-calculator", "Calculator"),
        ("lock-screen", "Lock"),
    ],
    [
        ("system-mic-mute-office", "Mic"),
        ("meeting-teams-mic", "Teams mic"),
        ("meeting-teams-camera", "Camera"),
        ("meeting-teams-share", "Share"),
        ("meeting-teams-hand", "Raise hand"),
        ("meeting-teams-leave", "Leave"),
    ],
];

const DEV_ROWS: [[(&str, &str); 6]; 3] = [
    [
        ("dev-terminal", "Terminal"),
        ("dev-vscode-terminal", "Code term"),
        ("dev-search", "Search"),
        ("dev-format", "Format"),
        ("dev-comment", "Comment"),
        ("dev-ai", "AI"),
    ],
    [
        ("dev-run-build", "Build"),
        ("dev-debug", "Debug"),
        ("dev-stop", "Stop"),
        ("dev-logs", "Output"),
        ("save", "Save"),
        ("undo", "Undo"),
    ],
    [
        ("copy", "Copy"),
        ("paste", "Paste"),
        ("win-snap-left", "Snap left"),
        ("win-snap-right", "Snap right"),
        ("switch-window", "Switch"),
        ("screenshot", "Screenshot"),
    ],
];

/// A 4x6 page of buttons from the preset library, ending in [`SOUND_ROW`]. The place of a preset
/// this OS does not have stays empty.
fn preset_page(
    id: &str,
    name: &str,
    rows: &[[(&str, &str); 6]; 3],
    presets: &[Preset],
) -> PageConfig {
    let cells = rows.iter().chain(std::iter::once(&SOUND_ROW)).flatten();
    let buttons = (0..)
        .zip(cells)
        .filter_map(|(slot, (preset, label))| {
            let p = presets.iter().find(|p| p.id == *preset)?;
            Some(ButtonDef {
                id: format!("{id}-{preset}"),
                slot,
                label: (*label).into(),
                face: p.face.clone(),
                bg: p.bg.clone(),
                fg: "#FFFFFF".into(),
                mode: p.mode,
                action: p.action.clone(),
                state: p.state.clone(),
            })
        })
        .collect();
    PageConfig {
        id: id.into(),
        name: name.into(),
        parent: None,
        rows: 4,
        cols: 6,
        buttons,
    }
}

/// Page ids of the button pages that slides of the default panel show.
pub const OFFICE_PAGE: &str = "office";
pub const DEV_PAGE: &str = "dev";

/// The default pages "office" and "dev", for `os` and with the programs of this computer.
pub fn preset_pages(os: TargetOs) -> [PageConfig; 2] {
    let presets = presets_where(os, &SystemResolver, |id| {
        OFFICE_ROWS
            .iter()
            .chain(&DEV_ROWS)
            .chain(std::iter::once(&SOUND_ROW))
            .flatten()
            .any(|(preset, _)| *preset == id)
    });
    [
        preset_page(OFFICE_PAGE, "Office & Call", &OFFICE_ROWS, &presets),
        preset_page(DEV_PAGE, "Dev", &DEV_ROWS, &presets),
    ]
}

/// The home page "main" with six buttons on a 3x5 grid, each with an icon of the built-in set
/// and shortcuts adapted to the OS (macOS: `meta` instead of `ctrl`, Show desktop = `f11`),
/// followed by [`preset_pages`].
pub fn default_deck(os: TargetOs) -> DeckConfig {
    use ButtonMode::{Hold, Tap};
    let hk = |chord: &str| ActionDef::Hotkey {
        chord: chord.into(),
    };
    let mac = os == TargetOs::MacOs;
    let primary = |k: &str| hk(&format!("{}+{k}", if mac { "meta" } else { "ctrl" }));
    DeckConfig {
        version: 1,
        home: "main".into(),
        pages: std::iter::once(PageConfig {
            id: "main".into(),
            name: "Main".into(),
            parent: None,
            rows: 3,
            cols: 5,
            buttons: vec![
                default_button("copy", 0, "Copy", "copy", "#1F2937", Tap, primary("c")),
                default_button("paste", 1, "Paste", "paste", "#1F2937", Tap, primary("v")),
                default_button("undo", 2, "Undo", "undo", "#1F2937", Tap, primary("z")),
                default_button(
                    "desktop",
                    3,
                    "Desktop",
                    "desktop",
                    "#1E3A8A",
                    Tap,
                    hk(if mac { "f11" } else { "meta+d" }),
                ),
                default_button(
                    "hello",
                    4,
                    "Hello",
                    "chat",
                    "#065F46",
                    Tap,
                    ActionDef::Text {
                        text: "Xin chào từ DeckStudio".into(),
                    },
                ),
                default_button("ptt", 5, "Talk", "push-to-talk", "#B91C1C", Hold, hk("f13")),
            ],
        })
        .chain(preset_pages(os))
        .collect(),
    }
}
