//! An [`AgentState`] made of fakes, for the tests of this crate.

use std::path::Path;
use std::sync::Arc;

use deckstudio_audio::FakeAudio;
use deckstudio_core::dashboard::DashboardStore;
use deckstudio_core::deck::{TargetOs, default_deck};
use deckstudio_core::deck_store::DeckStore;
use deckstudio_core::devices::DeviceStore;
use deckstudio_core::dispatcher::NoObs;
use deckstudio_core::icon_store::IconStore;
use deckstudio_core::input::RecordingBackend;
use deckstudio_core::launcher::RecordingLauncher;
use deckstudio_core::live::LiveHub;
use deckstudio_core::pairing::PairingManager;
use deckstudio_core::panel::panel_from_slides;
use deckstudio_core::panel_store::PanelStore;
use deckstudio_core::plugins::process::Timing;
use deckstudio_core::plugins::{Config, Fetch, Plugins, Release};
use deckstudio_core::server::AgentState;
use deckstudio_sound::{AudioOut, Playing, SoundError, SoundPlayer, SoundStore};

struct Silent;

impl AudioOut for Silent {
    fn play(&self, _path: &Path, _volume: f32) -> Result<Box<dyn Playing>, SoundError> {
        Err(SoundError::Decode("no sound in tests".into()))
    }
}

struct Offline;

impl Fetch for Offline {
    fn fetch(&self, _file: &str) -> Result<Vec<u8>, String> {
        Err("no network in tests".into())
    }
}

/// Like [`agent_state`], with plugins that can be turned off. The settings are in `dir`.
pub fn with_plugins(dir: &Path) -> AgentState {
    agent_state(dir).with_plugins(Plugins::new(Config {
        dir: dir.to_owned(),
        release: Release::new("0.0.0-test", "test", ""),
        local: None,
        fetch: Arc::new(Offline),
        windows_build: None,
        timing: Timing::default(),
    }))
}

/// Keeps its icons and sounds in `dir`; no phone is connected and nothing listens.
pub fn agent_state(dir: &Path) -> AgentState {
    let dashboard = DashboardStore::in_memory();
    let panel = PanelStore::in_memory(panel_from_slides(&dashboard.slides()));
    AgentState::new(
        Arc::new(DeckStore::in_memory(default_deck(TargetOs::Windows))),
        Arc::new(IconStore::open(dir.join("icons")).unwrap()),
        Arc::new(RecordingBackend::default()),
        Arc::new(RecordingLauncher::default()),
        Arc::new(SoundPlayer::new(Arc::new(Silent))),
        Arc::new(SoundStore::open(dir.join("sounds")).unwrap()),
        Arc::new(LiveHub::new()),
        Arc::new(NoObs),
        Arc::new(FakeAudio::default()),
        Arc::new(DeviceStore::in_memory()),
        Arc::new(PairingManager::new()),
        Arc::new(dashboard),
        Arc::new(panel),
        "TEST-PC".into(),
        "0.0.0-test".into(),
    )
}
