//! Live state: what OBS and the system audio are doing right now, and how
//! that changes the look of the deck buttons.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use tokio::sync::watch;

use crate::deck::{
    ActionDef, ButtonDef, DeckConfig, Face, Metric, ObsOp, StateSource, SystemOp,
    parse_state_source,
};
use crate::monitor::{MonitorReadings, monitor_label};
use crate::protocol::ServerMessage;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObsSnapshot {
    pub connected: bool,
    pub recording: bool,
    pub streaming: bool,
    pub scene: Option<String>,
    /// Input name -> muted.
    pub muted: HashMap<String, bool>,
    /// (scene, source) -> visible.
    pub visible: HashMap<(String, String), bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioSnapshot {
    /// Speakers: volume and speaker mute can be read and set.
    pub available: bool,
    /// Microphone (capture): `mic_muted` is meaningful. Independent of `available`.
    pub mic_available: bool,
    pub volume: u8,
    pub muted: bool,
    pub mic_muted: bool,
}

/// What a timer button shows. `running`: counting down `remaining_s`. `flash` > 0: it has
/// finished and is blinking (odd = on, even = off, 1..=[`TIMER_FLASH_TICKS`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimerView {
    pub remaining_s: u32,
    pub running: bool,
    pub flash: u8,
}

/// Ticks (seconds) a finished timer blinks: 5 on/off pairs.
pub const TIMER_FLASH_TICKS: u8 = 10;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveSnapshot {
    pub obs: ObsSnapshot,
    pub audio: AudioSnapshot,
    /// Latest rounded computer readings (`None` until the sampler has published once).
    pub monitor: Option<MonitorReadings>,
    /// Timer buttons that are running or blinking, by button id.
    pub timers: BTreeMap<String, TimerView>,
    /// `command` buttons whose process is running, by button id.
    pub running: BTreeSet<String>,
    /// The screen brightness can be changed (probed once at start; Windows only).
    pub brightness_available: bool,
}

/// The single place OBS and audio watchers write to and sessions read from.
#[derive(Debug)]
pub struct LiveHub {
    tx: watch::Sender<LiveSnapshot>,
    /// Ids of `command` buttons whose process failed or timed out.
    failures: tokio::sync::broadcast::Sender<String>,
}

impl Default for LiveHub {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveHub {
    pub fn new() -> Self {
        Self {
            tx: watch::channel(LiveSnapshot::default()).0,
            failures: tokio::sync::broadcast::channel(16).0,
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<LiveSnapshot> {
        self.tx.subscribe()
    }

    /// Applies `f` to the OBS part; subscribers are woken only if it changed.
    pub fn update_obs(&self, f: impl FnOnce(&mut ObsSnapshot)) {
        self.tx.send_if_modified(|s| {
            let before = s.obs.clone();
            f(&mut s.obs);
            s.obs != before
        });
    }

    pub fn update_audio(&self, a: AudioSnapshot) {
        self.tx.send_if_modified(|s| {
            if s.audio == a {
                return false;
            }
            s.audio = a;
            true
        });
    }

    pub fn update_monitor(&self, m: Option<MonitorReadings>) {
        self.tx.send_if_modified(|s| {
            if s.monitor == m {
                return false;
            }
            s.monitor = m;
            true
        });
    }

    pub fn update_timers(&self, t: BTreeMap<String, TimerView>) {
        self.tx.send_if_modified(|s| {
            if s.timers == t {
                return false;
            }
            s.timers = t;
            true
        });
    }

    /// Marks the `command` button `id` as running or finished.
    pub fn update_running(&self, id: &str, running: bool) {
        self.tx.send_if_modified(|s| {
            if running {
                s.running.insert(id.to_owned())
            } else {
                s.running.remove(id)
            }
        });
    }

    pub fn set_brightness_available(&self, available: bool) {
        self.tx.send_if_modified(|s| {
            if s.brightness_available == available {
                return false;
            }
            s.brightness_available = available;
            true
        });
    }

    /// A `command` button's process ended with a non-zero code or was killed on timeout.
    pub fn report_command_failure(&self, button_id: &str) {
        let _ = self.failures.send(button_id.to_owned());
    }

    pub fn subscribe_command_failures(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.failures.subscribe()
    }

    pub fn snapshot(&self) -> LiveSnapshot {
        self.tx.borrow().clone()
    }
}

/// How one button looks right now. `face`/`bg`/`label` are the on-state
/// overrides, present only while the button is on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveView {
    pub on: bool,
    pub unavailable: bool,
    pub level: Option<u8>,
    pub face: Option<Face>,
    pub bg: Option<String>,
    pub label: Option<String>,
}

enum Source {
    Obs(ObsSource),
    Speaker,
    Mic,
    Volume,
    Monitor(Metric),
    Timer,
    Command,
    Brightness,
}

enum ObsSource {
    Recording,
    Streaming,
    Scene(String),
    SourceMuted(String),
    SourceVisible(String, String),
}

fn source_of(b: &ButtonDef) -> Option<Source> {
    // An explicit `state.source` wins; an invalid one (validation rejects it
    // before it gets here) falls back to what the action implies.
    if let Some(explicit) = b
        .state
        .as_ref()
        .and_then(|s| s.source.as_deref())
        .and_then(|s| parse_state_source(s).ok())
    {
        return Some(Source::Obs(match explicit {
            StateSource::Recording => ObsSource::Recording,
            StateSource::Streaming => ObsSource::Streaming,
            StateSource::SourceMuted(n) => ObsSource::SourceMuted(n),
            StateSource::Scene(n) => ObsSource::Scene(n),
        }));
    }
    match &b.action {
        ActionDef::Obs { op, scene, source } => {
            let (scene, source) = (scene.clone().unwrap_or_default(), source.clone());
            Some(Source::Obs(match op {
                ObsOp::ToggleRecord => ObsSource::Recording,
                ObsOp::ToggleStream => ObsSource::Streaming,
                ObsOp::SetScene => ObsSource::Scene(scene),
                ObsOp::ToggleMute => ObsSource::SourceMuted(source.unwrap_or_default()),
                ObsOp::ToggleSource => ObsSource::SourceVisible(scene, source.unwrap_or_default()),
            }))
        }
        ActionDef::System { op } => Some(match op {
            SystemOp::Volume => Source::Volume,
            SystemOp::Mute => Source::Speaker,
            SystemOp::MicMute => Source::Mic,
        }),
        ActionDef::Monitor { metric } => Some(Source::Monitor(*metric)),
        ActionDef::Timer { .. } => Some(Source::Timer),
        ActionDef::Command { .. } => Some(Source::Command),
        ActionDef::Brightness { .. } => Some(Source::Brightness),
        _ => None,
    }
}

/// `mm:ss` of `secs`.
fn clock_text(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

/// Pure: what `b` should look like given `s`.
pub fn live_view(b: &ButtonDef, s: &LiveSnapshot) -> LiveView {
    let mut v = LiveView::default();
    let mut dynamic_label = None;
    let on = match source_of(b) {
        None => false,
        Some(Source::Obs(src)) => {
            v.unavailable = !s.obs.connected;
            s.obs.connected
                && match src {
                    ObsSource::Recording => s.obs.recording,
                    ObsSource::Streaming => s.obs.streaming,
                    ObsSource::Scene(n) => s.obs.scene.as_deref() == Some(n.as_str()),
                    ObsSource::SourceMuted(n) => s.obs.muted.get(&n).copied().unwrap_or(false),
                    ObsSource::SourceVisible(sc, so) => {
                        s.obs.visible.get(&(sc, so)).copied().unwrap_or(false)
                    }
                }
        }
        Some(Source::Speaker) => {
            v.unavailable = !s.audio.available;
            s.audio.available && s.audio.muted
        }
        Some(Source::Mic) => {
            v.unavailable = !s.audio.mic_available;
            s.audio.mic_available && s.audio.mic_muted
        }
        Some(Source::Volume) => {
            v.unavailable = !s.audio.available;
            v.level = Some(if s.audio.available { s.audio.volume } else { 0 });
            false
        }
        Some(Source::Monitor(metric)) => {
            v.label = s.monitor.as_ref().map(|m| monitor_label(metric, m));
            false
        }
        Some(Source::Timer) => match s.timers.get(&b.id) {
            Some(t) if t.running => {
                dynamic_label = Some(clock_text(t.remaining_s));
                true
            }
            Some(t) if t.flash > 0 => {
                dynamic_label = Some(clock_text(0));
                t.flash % 2 == 1
            }
            _ => false,
        },
        Some(Source::Command) => s.running.contains(&b.id),
        Some(Source::Brightness) => {
            v.unavailable = !s.brightness_available;
            false
        }
    };
    v.on = on;
    if on && let Some(st) = &b.state {
        v.face.clone_from(&st.on_face);
        v.bg.clone_from(&st.on_bg);
        v.label.clone_from(&st.on_label);
    }
    if dynamic_label.is_some() {
        v.label = dynamic_label;
    }
    v
}

/// The `state` message for `page_id`: only buttons whose [`LiveView`] changed
/// between `old` and `new`; `None` when nothing did.
pub fn state_message(
    deck: &DeckConfig,
    page_id: &str,
    icon_hash: &dyn Fn(&Face) -> Option<String>,
    old: &LiveSnapshot,
    new: &LiveSnapshot,
) -> Option<ServerMessage> {
    deck.state_message(page_id, icon_hash, old, new)
}
