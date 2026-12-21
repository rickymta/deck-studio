//! Test rig for dispatcher/server tests: recording backend and launcher, a fake audio output,
//! and a small multi-page deck that exercises every action.
#![allow(dead_code)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use deckstudio_audio::FakeAudio;
use deckstudio_core::deck::{
    ActionDef, ButtonDef, DeckConfig, Face, MediaKey, PageConfig, PageOp, TargetOs, default_deck,
};
use deckstudio_core::deck_store::DeckStore;
use deckstudio_core::dispatcher::{Dispatcher, ObsControl};
use deckstudio_core::input::RecordingBackend;
use deckstudio_core::launcher::RecordingLauncher;
use deckstudio_core::live::LiveHub;
use deckstudio_core::obs::ObsCommand;
use deckstudio_core::protocol::ButtonMode;
use deckstudio_sound::{AudioOut, Playing, SoundError, SoundPlayer, SoundStore};

/// Mono 8-bit PCM WAV of `secs` seconds at 8 kHz (silence).
pub fn wav(secs: u32) -> Vec<u8> {
    let rate = 8000u32;
    let data_len = rate * secs;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&8u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    v.extend(std::iter::repeat_n(128u8, data_len as usize));
    v
}

#[derive(Default)]
pub struct FakeOut {
    pub started: AtomicUsize,
    pub fail: AtomicBool,
    pub states: Mutex<Vec<Arc<FakeState>>>,
}

#[derive(Default)]
pub struct FakeState {
    pub stopped: AtomicBool,
}

struct FakePlaying(Arc<FakeState>);

impl Playing for FakePlaying {
    fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
    }
    fn finished(&self) -> bool {
        self.0.stopped.load(Ordering::SeqCst)
    }
}

impl AudioOut for FakeOut {
    fn play(&self, _path: &Path, _volume: f32) -> Result<Box<dyn Playing>, SoundError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(SoundError::Decode("corrupt sound".into()));
        }
        self.started.fetch_add(1, Ordering::SeqCst);
        let st = Arc::new(FakeState::default());
        self.states.lock().unwrap().push(st.clone());
        Ok(Box::new(FakePlaying(st)))
    }
}

/// Records the OBS commands it is given; can be told to fail.
#[derive(Default)]
pub struct FakeObs {
    pub commands: Mutex<Vec<ObsCommand>>,
    pub fail: AtomicBool,
}

impl FakeObs {
    pub fn commands(&self) -> Vec<ObsCommand> {
        self.commands.lock().unwrap().clone()
    }
}

impl ObsControl for FakeObs {
    fn command(&self, c: ObsCommand) -> Result<(), String> {
        if self.fail.load(Ordering::SeqCst) {
            return Err("secret detail: scene `Main` missing".into());
        }
        self.commands.lock().unwrap().push(c);
        Ok(())
    }
}

pub fn button(id: &str, slot: u16, mode: ButtonMode, action: ActionDef) -> ButtonDef {
    ButtonDef {
        id: id.into(),
        slot,
        label: id.into(),
        face: Face::None,
        bg: "#000000".into(),
        fg: "#FFFFFF".into(),
        mode,
        action,
        state: None,
    }
}

pub fn hotkey(chord: &str) -> ActionDef {
    ActionDef::Hotkey {
        chord: chord.into(),
    }
}

pub fn page(id: &str, parent: Option<&str>, buttons: Vec<ButtonDef>) -> PageConfig {
    PageConfig {
        id: id.into(),
        name: id.into(),
        parent: parent.map(Into::into),
        rows: 3,
        cols: 3,
        buttons,
    }
}

pub fn goto(op: PageOp, target: Option<&str>) -> ActionDef {
    ActionDef::Page {
        op,
        target: target.map(Into::into),
    }
}

/// `main` (home) → folder `sub`; second root page `other`.
pub fn sample_deck(sound_hash: &str) -> DeckConfig {
    use ButtonMode::{Hold, Tap};
    DeckConfig {
        version: 1,
        home: "main".into(),
        pages: vec![
            page(
                "main",
                None,
                vec![
                    button("copy", 1, Tap, hotkey("ctrl+c")),
                    button("ptt", 2, Hold, hotkey("f13")),
                    button("folder", 3, Tap, goto(PageOp::Open, Some("sub"))),
                    button("other", 4, Tap, goto(PageOp::Goto, Some("other"))),
                    button(
                        "web",
                        5,
                        Tap,
                        ActionDef::Url {
                            url: "https://example.com/x".into(),
                        },
                    ),
                    button(
                        "run",
                        6,
                        Tap,
                        ActionDef::Launch {
                            target: "notepad".into(),
                            args: vec!["a b".into(), "--c".into()],
                        },
                    ),
                    button(
                        "vol",
                        7,
                        Tap,
                        ActionDef::Media {
                            key: MediaKey::VolUp,
                        },
                    ),
                    button(
                        "beep",
                        8,
                        Tap,
                        ActionDef::Sound {
                            hash: sound_hash.into(),
                            volume: 70,
                        },
                    ),
                ],
            ),
            page(
                "sub",
                Some("main"),
                vec![button(
                    "inner",
                    1,
                    Tap,
                    ActionDef::Text { text: "hi".into() },
                )],
            ),
            page(
                "other",
                None,
                vec![button("home", 0, Tap, goto(PageOp::Goto, Some("main")))],
            ),
        ],
    }
}

pub struct Rig {
    pub deck: Arc<DeckStore>,
    pub backend: Arc<RecordingBackend>,
    pub launcher: Arc<RecordingLauncher>,
    pub out: Arc<FakeOut>,
    pub sound_store: Arc<SoundStore>,
    pub sound_hash: String,
    pub obs: Arc<FakeObs>,
    pub audio: Arc<FakeAudio>,
    pub hub: Arc<LiveHub>,
    pub dispatcher: Dispatcher,
    _dir: tempfile::TempDir,
}

impl Rig {
    pub fn new() -> Self {
        Self::build(None, Arc::new(RecordingLauncher::default()), sample_deck)
    }

    pub fn with_launcher(launcher: RecordingLauncher) -> Self {
        Self::build(None, Arc::new(launcher), sample_deck)
    }

    /// The default deck for Windows (copy/paste/undo/desktop/hello/ptt on `main`).
    pub fn default_windows() -> Self {
        Self::build(None, Arc::new(RecordingLauncher::default()), |_| {
            default_deck(TargetOs::Windows)
        })
    }

    pub fn with_deck(deck: DeckConfig) -> Self {
        Self::build(None, Arc::new(RecordingLauncher::default()), move |_| deck)
    }

    pub fn build(
        backend: Option<Arc<RecordingBackend>>,
        launcher: Arc<RecordingLauncher>,
        make_deck: impl FnOnce(&str) -> DeckConfig,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sound_store = Arc::new(SoundStore::open(dir.path().join("sounds")).unwrap());
        let sound_hash = sound_store.import(&wav(1), "wav").unwrap();
        let deck = Arc::new(DeckStore::in_memory(make_deck(&sound_hash)));
        let backend = backend.unwrap_or_default();
        let out = Arc::new(FakeOut::default());
        let obs = Arc::new(FakeObs::default());
        let audio = Arc::new(FakeAudio::new());
        let hub = Arc::new(LiveHub::new());
        let dispatcher = Dispatcher::new(
            deck.clone(),
            backend.clone(),
            launcher.clone(),
            Arc::new(SoundPlayer::new(out.clone())),
            sound_store.clone(),
            obs.clone(),
            audio.clone(),
            hub.clone(),
        );
        Self {
            deck,
            backend,
            launcher,
            out,
            sound_store,
            sound_hash,
            obs,
            audio,
            hub,
            dispatcher,
            _dir: dir,
        }
    }
}

/// A dispatcher over `deck` driving `backend`; launcher and sound are inert fakes.
pub fn dispatcher_with(
    deck: DeckConfig,
    backend: Arc<dyn deckstudio_core::input::InputBackend>,
) -> Dispatcher {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(SoundStore::open(dir.path().join("sounds")).unwrap());
    Dispatcher::new(
        Arc::new(DeckStore::in_memory(deck)),
        backend,
        Arc::new(RecordingLauncher::default()),
        Arc::new(SoundPlayer::new(Arc::new(FakeOut::default()))),
        store,
        Arc::new(FakeObs::default()),
        Arc::new(FakeAudio::new()),
        Arc::new(LiveHub::new()),
    )
}

/// One page `p` (1x`cols` grid) holding `buttons`.
pub fn single_page_deck(cols: u8, buttons: Vec<ButtonDef>) -> DeckConfig {
    let mut p = page("p", None, buttons);
    p.rows = 1;
    p.cols = cols;
    DeckConfig {
        version: 1,
        home: "p".into(),
        pages: vec![p],
    }
}
