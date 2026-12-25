//! Wire protocol v2: JSON over WebSocket (`GET /ws`), discriminated by `type`.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 2;

/// First byte of a decrypted `/audio` frame that holds sound (16-bit little-endian PCM) and
/// not a JSON message.
pub const AUDIO_FRAME: u8 = 0x01;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub width: u32,
    pub height: u32,
}

/// Messages sent by the phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClientMessage {
    Pair {
        device_id: String,
        device_name: String,
        nonce: String,
        proof: String,
    },
    Hello {
        protocol: u32,
        device_id: String,
        app_version: String,
        screen: Screen,
        /// Absent in phase-1 hellos; the protocol check rejects those first.
        #[serde(default)]
        nonce_c: String,
    },
    Auth {
        mac: String,
    },
    Press {
        button_id: String,
        /// Page the phone was showing; a stale one makes the agent ignore it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
    },
    Release {
        button_id: String,
        /// Page the phone was showing; a stale one makes the agent ignore it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
    },
    Ping {
        t: u64,
    },
    /// The finger on `button_id` turned out to be a swipe: drop that press.
    Cancel {
        button_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
    },
    /// Ask for the PNG behind a face `hash` (encrypted phase only).
    IconGet {
        hash: String,
    },
    /// Which periodic pushes this session wants; every `subscribe` sets both.
    Subscribe {
        stats: bool,
        #[serde(default)]
        procs: bool,
    },
    /// Transport button of the media widget (encrypted phase only).
    MediaCmd {
        cmd: MediaCmd,
    },
    TodoSet {
        id: String,
        done: bool,
    },
    /// Slider moved: `value` is 0-100. A stale `page_id` makes the agent ignore it.
    SetLevel {
        button_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
        value: u8,
    },
    /// The phone shows a slide whose button grid starts on this page of the deck; absent or
    /// unknown means `home`. Answered with a `layout` that carries the same `root`.
    DeckPage {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
    },
    /// Phone battery level (encrypted phase only); `pct > 100` is a bad message.
    Battery {
        pct: u8,
        charging: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaCmd {
    PlayPause,
    Next,
    Prev,
}

/// Messages sent by the agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ServerMessage {
    Paired {
        agent_id: String,
    },
    Challenge {
        nonce_s: String,
    },
    Welcome {
        agent_name: String,
        agent_version: String,
        agent_id: String,
    },
    Layout(LayoutMessage),
    Slides {
        order: Vec<SlideId>,
    },
    /// The widget pages to show; replaces `slides` for apps that know it.
    Panel(PanelMessage),
    Stats(StatsSnapshot),
    StatsHistory {
        interval_ms: u64,
        points: Vec<StatsPoint>,
    },
    /// The busiest processes; only to sessions with `subscribe procs=true`.
    Procs(ProcsMessage),
    /// What is playing on the computer.
    Media(MediaMessage),
    Weather(WeatherMessage),
    /// The cached weather no longer applies (place cleared or changed).
    WeatherClear {},
    Agenda {
        todos: Vec<Todo>,
    },
    Alerts(AlertSettings),
    Pong {
        t: u64,
    },
    /// Live state of buttons whose state changed (only the changed ones).
    State {
        buttons: Vec<ButtonState>,
    },
    /// Answer to `iconGet`: `png` is base64url (no padding).
    Icon {
        hash: String,
        png: String,
    },
    /// `/audio` only: the format of the sound frames that follow.
    Speaker {
        sample_rate: u32,
        channels: u16,
        frame_ms: u32,
    },
    /// The user wants this phone to turn its speaker on (open `/audio`).
    SpeakerStart {},
    /// `/audio` only: the user disconnected this speaker on the computer; do not come back.
    SpeakerStop {},
    /// The plugins that run on the computer, after `welcome` and whenever that changes.
    Plugins {
        ids: Vec<String>,
    },
    /// Something a plugin has for this phone; the agent does not look at `data`.
    PluginMessage {
        plugin: String,
        data: serde_json::Value,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

/// The enabled widget pages, in display order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelMessage {
    pub pages: Vec<PanelPageView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPageView {
    pub id: String,
    pub name: String,
    pub widgets: Vec<crate::panel::Widget>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutMessage {
    /// The page the phone last asked for with `deckPage`; absent for `home`. It says which
    /// button grids this layout is for, also while a folder below that page is shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    pub page_id: String,
    pub rows: u8,
    pub cols: u8,
    pub buttons: Vec<ButtonView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonView {
    pub id: String,
    pub slot: u16,
    pub label: String,
    #[serde(default)]
    pub face: FaceView,
    pub bg: String,
    pub fg: String,
    pub mode: ButtonMode,
    /// Live state of the button (e.g. recording, muted); `false` while `unavailable`.
    #[serde(default)]
    pub on: bool,
    /// The action cannot run right now (OBS not connected, no audio device).
    #[serde(default)]
    pub unavailable: bool,
    /// Slider position 0-100 (slider buttons only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
}

/// Live state of one button, sent in `state`. `face`/`bg`/`label` are the
/// "on" look and only present while the button is on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonState {
    pub id: String,
    pub on: bool,
    pub unavailable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// What a button shows besides its label.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FaceView {
    #[default]
    None,
    Image {
        hash: String,
    },
    Glyph {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ButtonMode {
    Tap,
    Hold,
    Slider,
    Confirm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SlideId {
    Details,
    Deck,
    Agenda,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuStats {
    pub name: String,
    pub load_pct: Option<f32>,
    #[serde(rename = "clockMHz")]
    pub clock_mhz: Option<u32>,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
    pub voltage_v: Option<f32>,
    pub core_load_pct: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuStats {
    pub name: String,
    pub load_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub hotspot_c: Option<f32>,
    pub power_w: Option<f32>,
    #[serde(rename = "vramUsedMB")]
    pub vram_used_mb: Option<u64>,
    #[serde(rename = "vramTotalMB")]
    pub vram_total_mb: Option<u64>,
    #[serde(rename = "clockMHz")]
    pub clock_mhz: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RamStats {
    #[serde(rename = "usedMB")]
    pub used_mb: u64,
    #[serde(rename = "totalMB")]
    pub total_mb: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskStats {
    pub name: String,
    #[serde(rename = "usedGB")]
    pub used_gb: u64,
    #[serde(rename = "totalGB")]
    pub total_gb: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetStats {
    pub down_bps: u64,
    pub up_bps: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsSnapshot {
    pub t: u64,
    pub cpu: CpuStats,
    pub gpu: Option<GpuStats>,
    pub ram: RamStats,
    pub disks: Vec<DiskStats>,
    pub net: NetStats,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsPoint {
    pub t: u64,
    pub cpu_load_pct: Option<f32>,
    pub gpu_load_pct: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub ram_pct: Option<f32>,
    pub down_bps: Option<u64>,
    pub up_bps: Option<u64>,
}

impl StatsPoint {
    pub fn from_snapshot(s: &StatsSnapshot) -> Self {
        let ram_pct = (s.ram.total_mb > 0)
            .then_some((s.ram.used_mb as f64 / s.ram.total_mb as f64 * 100.0) as f32);
        Self {
            t: s.t,
            cpu_load_pct: s.cpu.load_pct,
            gpu_load_pct: s.gpu.as_ref().and_then(|g| g.load_pct),
            cpu_temp_c: s.cpu.temp_c,
            gpu_temp_c: s.gpu.as_ref().and_then(|g| g.temp_c),
            ram_pct,
            down_bps: Some(s.net.down_bps),
            up_bps: Some(s.net.up_bps),
        }
    }
}

/// The top processes (at most 10 per list), busiest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcsMessage {
    pub by_cpu: Vec<ProcEntry>,
    pub by_mem: Vec<ProcEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcEntry {
    pub name: String,
    pub cpu_pct: f32,
    #[serde(rename = "memMB")]
    pub mem_mb: u64,
}

/// Serialises as `{"none":true}` for `Nothing`, else as the flat track object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "MediaWire", into = "MediaWire")]
pub enum MediaMessage {
    Nothing,
    Track(MediaTrack),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaTrack {
    /// Name of the app that is playing.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// Agent clock (ms) when `position_ms` was read.
    pub at: u64,
    /// Icon-store hash of the cover, fetched with `iconGet`.
    pub art: Option<String>,
}

impl MediaMessage {
    /// The message as it should be sent at `now_ms` (agent clock): phones count a playing
    /// track's position on from when the message arrives, so it must not be an old reading.
    #[must_use]
    pub fn as_of(self, now_ms: u64) -> Self {
        match self {
            Self::Track(mut t) if t.playing => {
                t.position_ms = t.position_ms.saturating_add(now_ms.saturating_sub(t.at));
                if t.duration_ms > 0 {
                    t.position_ms = t.position_ms.min(t.duration_ms);
                }
                t.at = now_ms;
                Self::Track(t)
            }
            other => other,
        }
    }
}

/// JSON shape of [`MediaMessage`].
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum MediaWire {
    Track(MediaTrack),
    Nothing { none: bool },
}

impl From<MediaWire> for MediaMessage {
    fn from(w: MediaWire) -> Self {
        match w {
            MediaWire::Track(t) => Self::Track(t),
            MediaWire::Nothing { .. } => Self::Nothing,
        }
    }
}

impl From<MediaMessage> for MediaWire {
    fn from(m: MediaMessage) -> Self {
        match m {
            MediaMessage::Track(t) => Self::Track(t),
            MediaMessage::Nothing => Self::Nothing { none: true },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherPlace {
    pub name: String,
    pub country: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherNow {
    pub temp_c: f32,
    pub code: u16,
    pub wind_kmh: f32,
    pub is_day: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDay {
    pub date: String,
    pub code: u16,
    pub max_c: f32,
    pub min_c: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherMessage {
    pub place: WeatherPlace,
    pub current: WeatherNow,
    pub daily: Vec<WeatherDay>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub id: String,
    pub title: String,
    pub note: String,
    pub due: Option<String>,
    /// Optional `"HH:MM"`, only together with `due`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_time: Option<String>,
    pub done: bool,
    pub order: u32,
}

/// Lead times (minutes) a timed to-do reminder may use.
pub const LEAD_CHOICES: [u16; 5] = [5, 15, 30, 60, 120];

/// Reminder and battery-alert settings the agent keeps and pushes to the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertSettings {
    pub todo_reminders: bool,
    pub lead_minutes: u16,
    pub day_time: String,
    pub battery_alerts: bool,
    pub battery_first: u8,
    pub battery_second: u8,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            todo_reminders: true,
            lead_minutes: 30,
            day_time: "09:00".to_string(),
            battery_alerts: true,
            battery_first: 20,
            battery_second: 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    UnsupportedProtocol,
    HelloRequired,
    BadMessage,
    UnknownButton,
    PairingFailed,
    UnknownDevice,
    AuthFailed,
    /// `/audio` only: this computer cannot send its sound.
    Unavailable,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(playing: bool, position_ms: u64, duration_ms: u64, at: u64) -> MediaMessage {
        MediaMessage::Track(MediaTrack {
            app: "Player".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            playing,
            position_ms,
            duration_ms,
            at,
            art: None,
        })
    }

    #[test]
    fn a_playing_track_moves_on_up_to_its_end() {
        let read = track(true, 10_000, 60_000, 1_000);
        assert_eq!(
            read.clone().as_of(6_000),
            track(true, 15_000, 60_000, 6_000)
        );
        assert_eq!(read.as_of(900_000), track(true, 60_000, 60_000, 900_000));
    }

    #[test]
    fn a_playing_track_of_unknown_length_has_no_end() {
        let read = track(true, 10_000, 0, 1_000);
        assert_eq!(read.as_of(901_000), track(true, 910_000, 0, 901_000));
    }

    #[test]
    fn a_playing_track_never_moves_back() {
        let read = track(true, 10_000, 60_000, 5_000);
        assert_eq!(read.as_of(4_000), track(true, 10_000, 60_000, 4_000));
    }

    #[test]
    fn what_is_not_playing_stays_as_it_was_read() {
        let paused = track(false, 10_000, 60_000, 1_000);
        assert_eq!(paused.clone().as_of(6_000), paused);
        assert_eq!(MediaMessage::Nothing.as_of(6_000), MediaMessage::Nothing);
    }
}
