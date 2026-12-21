//! Live state: what OBS and the system audio are doing right now, and how
//! that changes the look of the deck buttons.

use std::collections::HashMap;

use tokio::sync::watch;

use crate::deck::{
    ActionDef, ButtonDef, DeckConfig, Face, ObsOp, StateSource, SystemOp, parse_state_source,
};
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveSnapshot {
    pub obs: ObsSnapshot,
    pub audio: AudioSnapshot,
}

/// The single place OBS and audio watchers write to and sessions read from.
#[derive(Debug)]
pub struct LiveHub {
    tx: watch::Sender<LiveSnapshot>,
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
        _ => None,
    }
}

/// Pure: what `b` should look like given `s`.
pub fn live_view(b: &ButtonDef, s: &LiveSnapshot) -> LiveView {
    let mut v = LiveView::default();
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
    };
    v.on = on;
    if on && let Some(st) = &b.state {
        v.face.clone_from(&st.on_face);
        v.bg.clone_from(&st.on_bg);
        v.label.clone_from(&st.on_label);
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
