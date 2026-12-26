//! Tauri commands for the button editor: the deck, icons, sounds, presets and
//! a "try it" runner for actions.
//!
//! Blocking work (file I/O, image decoding, audio start-up, process launch,
//! keyboard synthesis) never runs on the UI or async threads: the commands that
//! do it are `async` and hand the work to `spawn_blocking`.

use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use deckstudio_core::deck::{
    ActionDef, DeckConfig, Face, PageConfig, PowerOp, check_http_url, command_hash, current_os,
    preset_pages,
};
use deckstudio_core::deck_store::{DeckSaveError, DeckStore};
use deckstudio_core::devices::StoreError;
use deckstudio_core::dispatcher::{Actions, task_manager};
use deckstudio_core::icon_store::{IconStore, MAX_ICON_INPUT};
use deckstudio_core::input::{InputBackend, InputError};
use deckstudio_core::keys::{Chord, Key, parse_chord};
use deckstudio_core::launcher::Launcher;
use deckstudio_core::live::LiveHub;
use deckstudio_core::panel::PanelConfig;
use deckstudio_core::panel_store::PanelStore;
use deckstudio_core::presets::{Preset, presets};
use deckstudio_core::runner::{
    BrightnessControl, CommandRunner, NoBrightness, NoPower, NoRunner, PowerControl,
};
use deckstudio_core::timers::{SystemClock, Timers};
use deckstudio_sound::{MAX_SOUND_BYTES, SoundPlayer, SoundStore};
use serde::Serialize;
use tauri::State;

use crate::Agent;
use crate::pairing_cmd::running;

const NOT_RUNNING: &str = "The DeckStudio agent is not running.";
/// Playback channel used by "try it" presses (a second press stops the sound).
const TEST_CHANNEL: &str = "__desktop_test";
/// Button id of "try it" runs of `command` and `timer` actions.
const TEST_BUTTON: &str = "__desktop_test";

/// What the last finished run of a `command` button printed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandOutput {
    pub exit_code: i32,
    pub lines: Vec<String>,
}

/// What phones show: the pages and the buttons.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Screen {
    pub panel: PanelConfig,
    pub deck: DeckConfig,
}

/// The message shown in the UI when the deck store cannot be opened.
pub fn deck_load_message(e: &StoreError) -> String {
    match e {
        StoreError::Corrupt { path, reason } => format!(
            "deck.json is corrupt: {reason} — fix or delete the file at {}",
            path.display()
        ),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinIcon {
    pub name: String,
    pub hash: String,
}

/// Everything the deck commands need; shared by the commands and kept in [`Agent`].
pub struct DeckApi {
    deck: Arc<DeckStore>,
    icons: Arc<IconStore>,
    sound_store: Arc<SoundStore>,
    backend: Arc<dyn InputBackend>,
    launcher: Arc<dyn Launcher>,
    sounds: Arc<SoundPlayer>,
    /// Imported but not (yet) used by a saved deck. Kept out of the clean-up on
    /// save so a save between "import" and "assign to a button" cannot delete them.
    imported_icons: Mutex<HashSet<String>>,
    imported_sounds: Mutex<HashSet<String>>,
    /// Serialises save+clean-up and import+register, so a clean-up never works from a
    /// stale deck and never sees a file whose import is not registered yet.
    gate: Mutex<()>,
    runner: Arc<dyn CommandRunner>,
    power: Arc<dyn PowerControl>,
    brightness: Arc<dyn BrightnessControl>,
    timers: Arc<Timers>,
}

impl DeckApi {
    pub fn new(
        deck: Arc<DeckStore>,
        icons: Arc<IconStore>,
        sound_store: Arc<SoundStore>,
        backend: Arc<dyn InputBackend>,
        launcher: Arc<dyn Launcher>,
        sounds: Arc<SoundPlayer>,
    ) -> Self {
        Self {
            deck,
            icons,
            sound_store,
            backend,
            launcher,
            sounds,
            imported_icons: Mutex::default(),
            imported_sounds: Mutex::default(),
            gate: Mutex::new(()),
            runner: Arc::new(NoRunner),
            power: Arc::new(NoPower),
            brightness: Arc::new(NoBrightness),
            timers: Arc::new(Timers::new(
                Arc::new(SystemClock::new()),
                Arc::new(LiveHub::new()),
                Box::new(|_| {}),
            )),
        }
    }

    /// Wires in the effects of `command`, `power`, `brightness` and `timer` actions (the
    /// same ones the phone's presses use).
    pub fn with_actions(mut self, actions: Actions) -> Self {
        self.runner = actions.runner;
        self.power = actions.power;
        self.brightness = actions.brightness;
        self.timers = actions.timers;
        self
    }

    /// Marks the stored `command` button `button_id` as confirmed: stores the hash of its
    /// program, args and folder, so it runs from the phone. Returns the new deck. The
    /// button must be saved first; only this desktop command can set `confirmed`.
    pub fn confirm_command(&self, button_id: &str) -> Result<DeckConfig, String> {
        let _gate = lock(&self.gate);
        let mut deck = self.deck.get();
        let button = deck
            .pages
            .iter_mut()
            .flat_map(|p| p.buttons.iter_mut())
            .find(|b| b.id == button_id)
            .ok_or_else(|| format!("button `{button_id}` is not saved yet; save the deck first"))?;
        let ActionDef::Command {
            program,
            args,
            cwd,
            confirmed,
        } = &mut button.action
        else {
            return Err(format!("button `{button_id}` is not a command"));
        };
        *confirmed = Some(command_hash(program, args, cwd.as_deref()));
        self.deck.save(deck).map_err(|e| match e {
            DeckSaveError::Invalid(e) => e.to_string(),
            DeckSaveError::Store(e) => format!("Cannot save the deck: {e}"),
        })?;
        Ok(self.deck.get())
    }

    /// Exit code and last lines of the latest finished run of the `command` button.
    pub fn command_output(&self, button_id: &str) -> Option<CommandOutput> {
        self.runner
            .last_output(button_id)
            .map(|(exit_code, lines)| CommandOutput { exit_code, lines })
    }

    /// Runs a power action after the UI's "Hold to run" (1.5 s) was completed. There is
    /// no other way to run one from the desktop.
    pub fn run_power_confirmed(&self, op: PowerOp) -> Result<(), String> {
        self.power.run(op)
    }

    pub fn get_deck(&self) -> DeckConfig {
        self.deck.get()
    }

    /// Stores the pages and the buttons, and returns what is stored then. Nothing is written
    /// unless both are valid. A half that did not change is left alone, so phones do not get
    /// it again: a new button layout lets go of the keys they hold.
    pub fn save_screen(
        &self,
        panels: &PanelStore,
        panel: PanelConfig,
        deck: DeckConfig,
    ) -> Result<Screen, String> {
        let _gate = lock(&self.gate);
        panel.validate().map_err(|e| e.to_string())?;
        if deck != self.deck.get() {
            self.store_deck(deck)?;
        }
        if panel != panels.get() {
            panels
                .save(panel)
                .map_err(|e| format!("The buttons are saved, but not the pages: {e}"))?;
        }
        Ok(Screen {
            panel: panels.get(),
            deck: self.deck.get(),
        })
    }

    #[cfg(test)]
    fn save_deck(&self, deck: DeckConfig) -> Result<(), String> {
        let _gate = lock(&self.gate);
        self.store_deck(deck)
    }

    /// Validates and stores the deck, then deletes images and sounds no button uses. The
    /// caller holds the gate.
    fn store_deck(&self, deck: DeckConfig) -> Result<(), String> {
        self.check_files(&deck)?;
        // Undo can bring back buttons of the deck being replaced: keep their files
        // for the rest of the session.
        let replaced = self.deck.get();
        lock(&self.imported_icons).extend(replaced.image_hashes());
        lock(&self.imported_sounds).extend(replaced.sound_hashes());
        self.deck.save(deck).map_err(|e| match e {
            DeckSaveError::Invalid(e) => e.to_string(),
            DeckSaveError::Store(e) => format!("Cannot save the deck: {e}"),
        })?;
        // Keep-sets come from what is stored now (not from the argument).
        let stored = self.deck.get();
        let mut keep_icons = stored.image_hashes();
        let mut keep_sounds = stored.sound_hashes();
        keep_icons.extend(lock(&self.imported_icons).iter().cloned());
        keep_sounds.extend(lock(&self.imported_sounds).iter().cloned());
        // Clean-up failures must not fail a save that already succeeded.
        if let Err(e) = self.icons.gc(&keep_icons) {
            tracing::warn!("cannot remove unused icons: {e}");
        }
        if let Err(e) = self.sound_store.gc(&keep_sounds) {
            tracing::warn!("cannot remove unused sounds: {e}");
        }
        Ok(())
    }

    /// Rejects buttons whose sound or image file does not exist (they would silently
    /// do nothing / draw nothing on the phone). The "Play sound" preset is a template
    /// with an empty hash: the user must pick a file before saving.
    fn check_files(&self, deck: &DeckConfig) -> Result<(), String> {
        for b in deck.pages.iter().flat_map(|p| &p.buttons) {
            if let ActionDef::Sound { hash, .. } = &b.action {
                if hash.is_empty() {
                    return Err(format!("button `{}`: choose a sound file", b.id));
                }
                if self.sound_store.path(hash).is_none() {
                    return Err(format!("button `{}`: sound file is missing", b.id));
                }
            }
            if let ActionDef::Command { cwd: Some(cwd), .. } = &b.action
                && !cwd.is_empty()
                && !Path::new(cwd).is_dir()
            {
                return Err(format!("button `{}`: the folder does not exist", b.id));
            }
            let on_face = b.state.as_ref().and_then(|s| s.on_face.as_ref());
            for face in [Some(&b.face), on_face].into_iter().flatten() {
                if let Face::Image { hash } = face
                    && self.icons.get(hash).is_none()
                {
                    return Err(format!("button `{}`: image is missing", b.id));
                }
            }
        }
        Ok(())
    }

    /// Imports the image at `path` (picked in the UI's file dialog); returns its hash.
    pub fn import_icon(&self, path: &Path) -> Result<String, String> {
        let bytes = read_regular_file(path, MAX_ICON_INPUT)?;
        let _gate = lock(&self.gate);
        let hash = self
            .icons
            .import(&bytes)
            .map_err(|e| format!("Cannot import the image: {e}"))?;
        lock(&self.imported_icons).insert(hash.clone());
        Ok(hash)
    }

    /// Imports the WAV/MP3/OGG file at `path`; returns its hash.
    pub fn import_sound(&self, path: &Path) -> Result<String, String> {
        let bytes = read_regular_file(path, MAX_SOUND_BYTES)?;
        let _gate = lock(&self.gate);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let hash = self
            .sound_store
            .import(&bytes, ext)
            .map_err(|e| format!("Cannot import the sound: {e}"))?;
        lock(&self.imported_sounds).insert(hash.clone());
        Ok(hash)
    }

    /// Base64 (standard alphabet) PNG for showing an icon in the UI.
    pub fn icon_data(&self, hash: &str) -> Result<String, String> {
        self.icons
            .get(hash)
            .map(|png| STANDARD.encode(png))
            .ok_or_else(|| format!("Icon {hash} was not found"))
    }

    pub fn builtin_icons(&self) -> Vec<BuiltinIcon> {
        self.icons
            .builtin_names()
            .into_iter()
            .filter_map(|name| {
                let hash = self.icons.builtin_hash(&name)?;
                Some(BuiltinIcon { name, hash })
            })
            .collect()
    }

    /// The id a try-it run of `button_id` uses: the real one when the button is in the
    /// stored deck (so "Last run" and the timer show it), `TEST_BUTTON` otherwise.
    fn run_id<'a>(&self, button_id: Option<&'a str>) -> (&'a str, bool) {
        match button_id {
            Some(id)
                if self
                    .deck
                    .get()
                    .pages
                    .iter()
                    .flat_map(|p| &p.buttons)
                    .any(|b| b.id == id) =>
            {
                (id, true)
            }
            _ => (TEST_BUTTON, false),
        }
    }

    /// Runs `action` once on this computer ("try it" in the editor). `button_id` is the
    /// button being edited: a command or timer runs under it when it is saved.
    ///
    /// Trust model: the phone is untrusted; the desktop UI and `deck.json` are trusted.
    /// A command runs only when its `confirmed` hash matches its program, args and
    /// folder (and, for a saved button, the stored deck says the same), so editing a
    /// command needs a new confirmation.
    pub fn run_action_as(&self, action: &ActionDef, button_id: Option<&str>) -> Result<(), String> {
        let (run_id, stored) = self.run_id(button_id);
        match action {
            ActionDef::Hotkey { chord } => {
                let parsed =
                    parse_chord(chord).map_err(|e| format!("Invalid hotkey `{chord}`: {e}"))?;
                self.tap_chord(&parsed).map_err(|e| e.to_string())
            }
            ActionDef::Text { text } => self.backend.type_text(text).map_err(|e| e.to_string()),
            ActionDef::Launch { target, args } => self.launcher.launch(target, args),
            ActionDef::Url { url } => {
                check_http_url(url).map_err(|why| format!("Refusing to open `{url}`: {why}"))?;
                self.launcher.open_url(url)
            }
            ActionDef::Media { key } => self.backend.media(*key).map_err(|e| e.to_string()),
            ActionDef::Sound { hash, volume } => {
                let path = self
                    .sound_store
                    .path(hash)
                    .ok_or("The sound file is missing. Choose a sound file first.")?;
                self.sounds
                    .toggle(TEST_CHANNEL, &path, *volume)
                    .map_err(|e| e.to_string())
            }
            ActionDef::Page { .. } => Err("Page actions only work on the phone.".to_owned()),
            ActionDef::Obs { .. } | ActionDef::System { .. } => {
                Err("OBS and system actions run through the OBS commands.".to_owned())
            }
            ActionDef::Command {
                program,
                args,
                cwd,
                confirmed,
            } => {
                // Same rule as on the phone: only a confirmed command runs.
                let expected = command_hash(program, args, cwd.as_deref());
                if confirmed.as_deref() != Some(expected.as_str()) {
                    return Err("Confirm this command first.".to_owned());
                }
                if stored {
                    let deck = self.deck.get();
                    let saved = deck
                        .pages
                        .iter()
                        .flat_map(|p| &p.buttons)
                        .find(|b| b.id == run_id);
                    let ok = matches!(
                        saved.map(|b| &b.action),
                        Some(ActionDef::Command { confirmed: Some(c), .. }) if *c == expected
                    );
                    if !ok {
                        return Err("Confirm this command first.".to_owned());
                    }
                }
                self.runner.start(run_id, program, args, cwd.as_deref())
            }
            ActionDef::Power { .. } => {
                Err("Hold the button on the phone or use Hold to run.".to_owned())
            }
            ActionDef::Monitor { .. } => self.launcher.launch(task_manager(), &[]),
            ActionDef::Timer { minutes } => {
                self.timers.toggle(run_id, *minutes);
                Ok(())
            }
            ActionDef::Brightness { op } => self
                .brightness
                .step(*op == deckstudio_core::deck::BrightnessOp::Up)
                .map(|_| ()),
        }
    }

    /// [`Self::run_action_as`] without a button (tests).
    #[cfg(test)]
    pub fn run_action(&self, action: &ActionDef) -> Result<(), String> {
        self.run_action_as(action, None)
    }

    /// Presses the modifiers and the key, then releases them in reverse order.
    /// Whatever went down is released again if a later step fails.
    fn tap_chord(&self, chord: &Chord) -> Result<(), InputError> {
        let keys: Vec<Key> = chord
            .modifiers
            .iter()
            .copied()
            .chain(std::iter::once(chord.key))
            .collect();
        let mut down = 0;
        let mut result = Ok(());
        for key in &keys {
            match self.backend.key_down(*key) {
                Ok(()) => down += 1,
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        for key in keys[..down].iter().rev() {
            if let Err(e) = self.backend.key_up(*key) {
                tracing::warn!("cannot release {key:?}: {e}");
            }
        }
        result
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Reads a regular file, at most `max + 1` bytes (so the stores can report
/// "too large" without this reading an arbitrarily big file).
fn read_regular_file(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot read {shown}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown} is not a regular file"));
    }
    let file = std::fs::File::open(path).map_err(|e| format!("Cannot read {shown}: {e}"))?;
    let mut bytes = Vec::new();
    file.take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Cannot read {shown}: {e}"))?;
    Ok(bytes)
}

// ------------------------------------------------------------- commands

fn api(agent: &Agent) -> Result<Arc<DeckApi>, String> {
    agent
        .deck_api
        .clone()
        // A failed start (e.g. a corrupt deck.json) leaves its message in `error`.
        .ok_or_else(|| {
            agent
                .error
                .clone()
                .unwrap_or_else(|| NOT_RUNNING.to_owned())
        })
}

pub(crate) async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("Background task failed: {e}"))?
}

/// The deck, or the reason it cannot be shown (e.g. a corrupt `deck.json`).
#[tauri::command]
pub fn get_deck(agent: State<'_, Agent>) -> Result<DeckConfig, String> {
    Ok(api(&agent)?.get_deck())
}

/// Stores what the editor holds and pushes what changed to the phones.
#[tauri::command]
pub async fn save_screen(
    agent: State<'_, Agent>,
    panel: PanelConfig,
    deck: DeckConfig,
) -> Result<Screen, String> {
    let panels = running(&agent)?.panel().clone();
    let api = api(&agent)?;
    blocking(move || api.save_screen(&panels, panel, deck)).await
}

/// The button sets that the page templates "Office & Call" and "Dev" show.
#[tauri::command]
pub async fn template_button_sets() -> Result<Vec<PageConfig>, String> {
    // Looks for the programs of this computer.
    blocking(|| Ok(preset_pages(current_os()).into())).await
}

#[tauri::command]
pub async fn import_icon(agent: State<'_, Agent>, path: String) -> Result<String, String> {
    let api = api(&agent)?;
    blocking(move || api.import_icon(Path::new(&path))).await
}

#[tauri::command]
pub async fn import_sound(agent: State<'_, Agent>, path: String) -> Result<String, String> {
    let api = api(&agent)?;
    blocking(move || api.import_sound(Path::new(&path))).await
}

#[tauri::command]
pub async fn icon_data(agent: State<'_, Agent>, hash: String) -> Result<String, String> {
    let api = api(&agent)?;
    blocking(move || api.icon_data(&hash)).await
}

#[tauri::command]
pub fn builtin_icons(agent: State<'_, Agent>) -> Result<Vec<BuiltinIcon>, String> {
    Ok(api(&agent)?.builtin_icons())
}

#[tauri::command]
pub fn list_presets() -> Vec<Preset> {
    presets(current_os())
}

/// Confirms the saved `command` button and returns the updated deck.
#[tauri::command]
pub async fn confirm_command(
    agent: State<'_, Agent>,
    button_id: String,
) -> Result<DeckConfig, String> {
    let api = api(&agent)?;
    blocking(move || api.confirm_command(&button_id)).await
}

/// Exit code and last lines of the button's latest finished run; `null` before any.
#[tauri::command]
pub fn command_output(
    agent: State<'_, Agent>,
    button_id: String,
) -> Result<Option<CommandOutput>, String> {
    Ok(api(&agent)?.command_output(&button_id))
}

/// Runs a power action. The UI calls this only after the 1.5 s "Hold to run".
#[tauri::command]
pub async fn run_power_confirmed(agent: State<'_, Agent>, op: PowerOp) -> Result<(), String> {
    let api = api(&agent)?;
    blocking(move || api.run_power_confirmed(op)).await
}

#[tauri::command]
pub async fn run_action(
    agent: State<'_, Agent>,
    action: ActionDef,
    button_id: Option<String>,
) -> Result<Option<u8>, String> {
    // OBS and system actions go through the OBS client / audio device, not the input
    // backend; `system.volume` answers the current level (it only reads).
    if matches!(action, ActionDef::Obs { .. } | ActionDef::System { .. }) {
        return crate::obs_cmd::parts(&agent)?.run(&action).await;
    }
    let api = api(&agent)?;
    blocking(move || api.run_action_as(&action, button_id.as_deref())).await?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use deckstudio_core::deck::{ButtonDef, Face, PageConfig, TargetOs, default_deck};
    use deckstudio_core::input::{InputEvent, RecordingBackend};
    use deckstudio_core::keys::Key;
    use deckstudio_core::launcher::{LaunchCall, RecordingLauncher};
    use deckstudio_core::protocol::ButtonMode;
    use deckstudio_sound::{AudioOut, Playing, SoundError};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct FakePlaying(Arc<AtomicBool>);
    impl Playing for FakePlaying {
        fn stop(&self) {
            self.0.store(true, Ordering::SeqCst);
        }
        fn finished(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[derive(Default)]
    struct FakeOut {
        started: AtomicUsize,
    }
    impl AudioOut for FakeOut {
        fn play(&self, _path: &Path, _volume: f32) -> Result<Box<dyn Playing>, SoundError> {
            self.started.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(FakePlaying(Arc::new(AtomicBool::new(false)))))
        }
    }

    struct Rig {
        _dir: tempfile::TempDir,
        dir: PathBuf,
        api: DeckApi,
        backend: Arc<RecordingBackend>,
        launcher: Arc<RecordingLauncher>,
        out: Arc<FakeOut>,
    }

    fn rig_with(launcher: RecordingLauncher) -> Rig {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let backend = Arc::new(RecordingBackend::default());
        let launcher = Arc::new(launcher);
        let out = Arc::new(FakeOut::default());
        let api = DeckApi::new(
            Arc::new(DeckStore::in_memory(default_deck(TargetOs::Windows))),
            Arc::new(IconStore::open(dir.join("icons")).unwrap()),
            Arc::new(SoundStore::open(dir.join("sounds")).unwrap()),
            backend.clone(),
            launcher.clone(),
            Arc::new(SoundPlayer::new(out.clone())),
        );
        Rig {
            _dir: tmp,
            dir,
            api,
            backend,
            launcher,
            out,
        }
    }

    fn rig() -> Rig {
        rig_with(RecordingLauncher::default())
    }

    fn png_file(dir: &Path, name: &str, shade: u8) -> PathBuf {
        let img = image::RgbaImage::from_pixel(40, 30, image::Rgba([shade, 80, 200, 255]));
        let path = dir.join(name);
        img.save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        path
    }

    /// 0.1 s of silence, 8-bit mono 8 kHz.
    fn wav_file(dir: &Path, name: &str) -> PathBuf {
        let samples = vec![128u8; 800];
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&1u16.to_le_bytes()); // mono
        b.extend_from_slice(&8000u32.to_le_bytes());
        b.extend_from_slice(&8000u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&8u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        b.extend_from_slice(&samples);
        let path = dir.join(name);
        std::fs::write(&path, b).unwrap();
        path
    }

    fn button(id: &str, face: Face, action: ActionDef) -> ButtonDef {
        ButtonDef {
            id: id.into(),
            slot: 1,
            label: id.into(),
            face,
            bg: "#1F2937".into(),
            fg: "#E8ECF4".into(),
            mode: ButtonMode::Tap,
            action,
            state: None,
        }
    }

    fn deck_of(buttons: Vec<ButtonDef>) -> DeckConfig {
        DeckConfig {
            version: 1,
            home: "main".into(),
            pages: vec![PageConfig {
                id: "main".into(),
                name: "Main".into(),
                parent: None,
                rows: 3,
                cols: 5,
                buttons,
            }],
        }
    }

    fn text(t: &str) -> ActionDef {
        ActionDef::Text { text: t.into() }
    }

    // -- save_screen

    /// A panel store with one page called `name`, and what to save in it.
    fn panel_named(name: &str) -> PanelConfig {
        serde_json::from_value(serde_json::json!({
            "version": 1,
            "pages": [{
                "id": "home", "name": name, "icon": "home", "enabled": true, "widgets": []
            }]
        }))
        .unwrap()
    }

    #[test]
    fn save_screen_writes_nothing_unless_both_are_valid() {
        let r = rig();
        let panels = PanelStore::in_memory(panel_named("Old"));
        let before = r.api.get_deck();
        let deck = || deck_of(vec![button("t", Face::None, text("hi"))]);

        assert!(r.api.save_screen(&panels, panel_named(""), deck()).is_err());
        assert_eq!(r.api.get_deck(), before);

        let mut bad = deck();
        bad.home = "nowhere".into();
        assert!(r.api.save_screen(&panels, panel_named("New"), bad).is_err());
        assert_eq!(panels.get(), panel_named("Old"));

        let saved = r
            .api
            .save_screen(&panels, panel_named("New"), deck())
            .unwrap();
        assert_eq!((saved.panel, saved.deck), (panel_named("New"), deck()));
        assert_eq!(
            (panels.get(), r.api.get_deck()),
            (panel_named("New"), deck())
        );
    }

    #[test]
    fn save_screen_pushes_only_what_changed() {
        let r = rig();
        let panels = PanelStore::in_memory(panel_named("Old"));
        let (mut decks, mut pages) = (r.api.deck.subscribe(), panels.subscribe());
        let mut pushed = |panel, deck| {
            r.api.save_screen(&panels, panel, deck).unwrap();
            (decks.try_recv().is_ok(), pages.try_recv().is_ok())
        };
        let first = default_deck(TargetOs::Windows);
        let other = || deck_of(vec![button("t", Face::None, text("hi"))]);
        assert_eq!(pushed(panel_named("Old"), first.clone()), (false, false));
        assert_eq!(pushed(panel_named("New"), first), (false, true));
        assert_eq!(pushed(panel_named("New"), other()), (true, false));
        assert_eq!(pushed(panel_named("Both"), deck_of(vec![])), (true, true));
    }

    #[test]
    fn save_screen_says_when_only_the_buttons_were_saved() {
        let r = rig();
        let dir = r.dir.join("gone");
        std::fs::create_dir(&dir).unwrap();
        let panels =
            PanelStore::load_or_create(dir.join("panel.json"), || panel_named("Old")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::write(&dir, "in the way").unwrap();
        let deck = deck_of(vec![]);

        let err = r
            .api
            .save_screen(&panels, panel_named("New"), deck.clone())
            .unwrap_err();
        assert!(err.starts_with("The buttons are saved, but not the pages"));
        assert_eq!((panels.get(), r.api.get_deck()), (panel_named("Old"), deck));
    }

    // -- save_deck

    #[test]
    fn save_deck_error_message_names_the_button() {
        let r = rig();
        let before = r.api.get_deck();
        let mut b = button("shout", Face::None, text("hi"));
        b.mode = ButtonMode::Hold; // hold needs a hotkey
        let err = r.api.save_deck(deck_of(vec![b])).unwrap_err();
        assert!(err.contains("shout"), "{err}");
        assert!(err.contains("hold"), "{err}");
        assert_eq!(
            r.api.get_deck(),
            before,
            "a rejected deck must not be stored"
        );

        let bad_page = deck_of(vec![button(
            "go",
            Face::None,
            ActionDef::Page {
                op: deckstudio_core::deck::PageOp::Goto,
                target: Some("nowhere".into()),
            },
        )]);
        let err = r.api.save_deck(bad_page).unwrap_err();
        assert!(err.contains("go") && err.contains("nowhere"), "{err}");
    }

    #[test]
    fn save_deck_removes_unused_files_but_keeps_fresh_imports() {
        let r = rig();
        let img = png_file(&r.dir, "a.png", 10);
        let used = r.api.import_icon(&img).unwrap();
        let stale = r.dir.join("icons").join("0123456789abcdef.png");
        std::fs::write(&stale, b"old").unwrap();

        // Saved without the icon: stale file goes, the fresh import stays.
        r.api.save_deck(deck_of(vec![])).unwrap();
        assert!(!stale.exists(), "unused icon must be collected");
        assert!(r.api.icon_data(&used).is_ok(), "fresh import must survive");

        // Used by a button: stays after later saves too.
        let with = deck_of(vec![button(
            "pic",
            Face::Image { hash: used.clone() },
            text("x"),
        )]);
        r.api.save_deck(with).unwrap();
        r.api.save_deck(deck_of(vec![])).unwrap();
        assert!(r.api.icon_data(&used).is_ok());
    }

    #[test]
    fn on_face_icons_are_kept_and_checked() {
        use deckstudio_core::deck::StateDef;
        let r = rig();
        let img = r.api.import_icon(&png_file(&r.dir, "a.png", 33)).unwrap();
        let with_on_face = |hash: &str| {
            let mut b = button("rec", Face::None, text("x"));
            b.state = Some(StateDef {
                on_face: Some(Face::Image { hash: hash.into() }),
                ..StateDef::default()
            });
            deck_of(vec![b])
        };
        r.api.save_deck(with_on_face(&img)).unwrap();
        // Replace with an empty deck twice: only the stored deck keeps it via the
        // replaced-deck rule once, so check the hash set directly as well.
        assert!(with_on_face(&img).image_hashes().contains(&img));
        r.api.save_deck(with_on_face(&img)).unwrap();
        assert!(r.api.icon_data(&img).is_ok(), "on-face icon survives gc");
        let err = r
            .api
            .save_deck(with_on_face("0123456789abcdef"))
            .unwrap_err();
        assert!(
            err.contains("`rec`") && err.contains("image is missing"),
            "{err}"
        );
    }

    #[test]
    fn files_of_a_replaced_deck_survive_so_undo_still_works() {
        let r = rig();
        let img = r.api.import_icon(&png_file(&r.dir, "a.png", 21)).unwrap();
        let snd = r.api.import_sound(&wav_file(&r.dir, "b.wav")).unwrap();
        let mut sound_button = button(
            "snd",
            Face::None,
            ActionDef::Sound {
                hash: snd.clone(),
                volume: 100,
            },
        );
        sound_button.slot = 2;
        let with = deck_of(vec![
            button("pic", Face::Image { hash: img.clone() }, text("x")),
            sound_button,
        ]);
        r.api.save_deck(with).unwrap();
        // Remove the buttons (the editor's delete), save, then "undo" and save again.
        r.api.save_deck(deck_of(vec![])).unwrap();
        r.api.save_deck(deck_of(vec![])).unwrap();
        assert!(r.api.icon_data(&img).is_ok(), "image of replaced deck kept");
        assert!(
            r.api.sound_store.path(&snd).is_some(),
            "sound of replaced deck kept"
        );
    }

    #[test]
    fn save_deck_collects_unused_sounds() {
        let r = rig();
        let stale = r.dir.join("sounds").join("0123456789abcdef.wav");
        std::fs::write(&stale, b"old").unwrap();
        r.api.save_deck(deck_of(vec![])).unwrap();
        assert!(!stale.exists());
    }

    #[test]
    fn save_deck_rejects_missing_sound_and_image_files() {
        let r = rig();
        let before = r.api.get_deck();
        let snd = |h: &str| ActionDef::Sound {
            hash: h.into(),
            volume: 100,
        };
        let err = r
            .api
            .save_deck(deck_of(vec![button("boom", Face::None, snd(""))]))
            .unwrap_err();
        assert!(
            err.contains("`boom`") && err.contains("choose a sound file"),
            "{err}"
        );
        let err = r
            .api
            .save_deck(deck_of(vec![button(
                "boom",
                Face::None,
                snd("0123456789abcdef"),
            )]))
            .unwrap_err();
        assert!(
            err.contains("`boom`") && err.contains("sound file is missing"),
            "{err}"
        );
        let err = r
            .api
            .save_deck(deck_of(vec![button(
                "pic",
                Face::Image {
                    hash: "0123456789abcdef".into(),
                },
                text("x"),
            )]))
            .unwrap_err();
        assert!(
            err.contains("`pic`") && err.contains("image is missing"),
            "{err}"
        );
        assert_eq!(r.api.get_deck(), before);

        // Existing files (imported sound, imported image, builtin image) are accepted.
        let sound = r.api.import_sound(&wav_file(&r.dir, "b.wav")).unwrap();
        let img = r.api.import_icon(&png_file(&r.dir, "a.png", 5)).unwrap();
        let builtin = r.api.icons.builtin_hash("copy").unwrap();
        let mut b2 = button("b2", Face::Image { hash: builtin }, text("x"));
        b2.slot = 2;
        r.api
            .save_deck(deck_of(vec![
                button("s", Face::Image { hash: img }, snd(&sound)),
                b2,
            ]))
            .unwrap();
    }

    #[test]
    fn concurrent_saves_never_delete_files_the_stored_deck_uses() {
        let r = Arc::new(rig());
        let img = r.api.import_icon(&png_file(&r.dir, "a.png", 7)).unwrap();
        // As in a later session: the import is no longer protected by the pending set.
        r.api.imported_icons.lock().unwrap().clear();
        let with = deck_of(vec![button(
            "p",
            Face::Image { hash: img.clone() },
            text("x"),
        )]);
        let without = deck_of(vec![]);
        for _ in 0..150 {
            let handles: Vec<_> = [with.clone(), without.clone(), with.clone(), without.clone()]
                .into_iter()
                .map(|d| {
                    let r = r.clone();
                    std::thread::spawn(move || {
                        let _ = r.api.save_deck(d);
                    })
                })
                .collect();
            for h in handles {
                h.join().unwrap();
            }
            if r.api.get_deck().image_hashes().contains(&img) {
                assert!(r.api.icon_data(&img).is_ok(), "stored deck lost its icon");
            } else {
                // Re-create it for the next round (re-import is idempotent by hash).
                let again = r.api.import_icon(&r.dir.join("a.png")).unwrap();
                assert_eq!(again, img);
                r.api.imported_icons.lock().unwrap().clear();
            }
        }
    }

    #[test]
    fn an_import_racing_a_save_is_never_collected() {
        let r = Arc::new(rig());
        let saver = {
            let r = r.clone();
            std::thread::spawn(move || {
                for _ in 0..300 {
                    r.api.save_deck(deck_of(vec![])).unwrap();
                }
            })
        };
        for i in 0..40u8 {
            let path = png_file(&r.dir, &format!("i{i}.png"), i);
            let hash = r.api.import_icon(&path).unwrap();
            assert!(r.api.icon_data(&hash).is_ok(), "import {i} was collected");
        }
        saver.join().unwrap();
    }

    // -- imports

    #[test]
    fn import_icon_accepts_an_image_and_returns_a_hash() {
        let r = rig();
        let hash = r.api.import_icon(&png_file(&r.dir, "a.png", 10)).unwrap();
        assert_eq!(hash.len(), 16);
        let b64 = r.api.icon_data(&hash).unwrap();
        let bytes = STANDARD.decode(b64).unwrap();
        assert_eq!(&bytes[..4], b"\x89PNG");
    }

    #[test]
    fn import_icon_errors_are_readable() {
        let r = rig();
        // a folder
        let err = r.api.import_icon(&r.dir).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        // missing
        let err = r.api.import_icon(&r.dir.join("nope.png")).unwrap_err();
        assert!(err.contains("nope.png"), "{err}");
        // garbage
        let junk = r.dir.join("junk.png");
        std::fs::write(&junk, b"this is not an image").unwrap();
        let err = r.api.import_icon(&junk).unwrap_err();
        assert!(err.to_lowercase().contains("image"), "{err}");
        // oversized
        let big = r.dir.join("big.png");
        std::fs::write(&big, vec![0u8; MAX_ICON_INPUT + 1]).unwrap();
        let err = r.api.import_icon(&big).unwrap_err();
        assert!(err.contains("10 MB"), "{err}");
    }

    #[test]
    fn import_sound_accepts_wav_and_rejects_the_rest() {
        let r = rig();
        let hash = r.api.import_sound(&wav_file(&r.dir, "beep.wav")).unwrap();
        assert_eq!(hash.len(), 16);
        assert!(r.api.sound_store.path(&hash).is_some());

        let txt = r.dir.join("notes.txt");
        std::fs::write(&txt, b"hello").unwrap();
        let err = r.api.import_sound(&txt).unwrap_err();
        assert!(err.contains("WAV, MP3 or OGG"), "{err}");

        let noext = r.dir.join("noext");
        std::fs::write(&noext, b"hello").unwrap();
        assert!(r.api.import_sound(&noext).is_err());

        let err = r.api.import_sound(&r.dir).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");

        let broken = r.dir.join("broken.wav");
        std::fs::write(&broken, b"not audio at all").unwrap();
        let err = r.api.import_sound(&broken).unwrap_err();
        assert!(err.contains("decode"), "{err}");

        let big = r.dir.join("big.wav");
        std::fs::write(&big, vec![0u8; MAX_SOUND_BYTES + 1]).unwrap();
        let err = r.api.import_sound(&big).unwrap_err();
        assert!(err.contains("10 MB"), "{err}");
    }

    // -- icons

    #[test]
    fn builtin_icons_lists_every_name_with_its_hash() {
        let r = rig();
        let list = r.api.builtin_icons();
        assert_eq!(list.len(), r.api.icons.builtin_names().len());
        assert!(list.len() >= 40);
        let copy = list.iter().find(|i| i.name == "copy").unwrap();
        assert_eq!(Some(copy.hash.clone()), r.api.icons.builtin_hash("copy"));
        // Builtin hashes can be shown with `icon_data`.
        assert!(r.api.icon_data(&copy.hash).is_ok());
    }

    #[test]
    fn icon_data_rejects_unknown_hashes() {
        let r = rig();
        assert!(
            r.api
                .icon_data("0123456789abcdef")
                .unwrap_err()
                .contains("not found")
        );
        assert!(r.api.icon_data("../../etc/passwd").is_err());
    }

    // -- run_action

    #[test]
    fn run_action_presses_a_hotkey_and_types_text() {
        let r = rig();
        r.api
            .run_action(&ActionDef::Hotkey {
                chord: "ctrl+shift+m".into(),
            })
            .unwrap();
        assert_eq!(
            r.backend.events(),
            vec![
                InputEvent::Down(Key::Ctrl),
                InputEvent::Down(Key::Shift),
                InputEvent::Down(Key::Char('m')),
                InputEvent::Up(Key::Char('m')),
                InputEvent::Up(Key::Shift),
                InputEvent::Up(Key::Ctrl),
            ]
        );
        r.api.run_action(&text("hello")).unwrap();
        assert_eq!(
            r.backend.events().last(),
            Some(&InputEvent::Text("hello".into()))
        );
        let err = r
            .api
            .run_action(&ActionDef::Hotkey {
                chord: "ctrl+".into(),
            })
            .unwrap_err();
        assert!(err.contains("ctrl+"), "{err}");
    }

    #[test]
    fn run_action_launch_url_and_media() {
        let r = rig();
        r.api
            .run_action(&ActionDef::Launch {
                target: "calc.exe".into(),
                args: vec!["/x".into()],
            })
            .unwrap();
        r.api
            .run_action(&ActionDef::Url {
                url: "https://example.com".into(),
            })
            .unwrap();
        assert_eq!(
            r.launcher.calls(),
            vec![
                LaunchCall::Launch {
                    target: "calc.exe".into(),
                    args: vec!["/x".into()]
                },
                LaunchCall::Url("https://example.com".into()),
            ]
        );
        r.api
            .run_action(&ActionDef::Media {
                key: deckstudio_core::deck::MediaKey::Mute,
            })
            .unwrap();
        assert_eq!(
            r.backend.events(),
            vec![InputEvent::Media(deckstudio_core::deck::MediaKey::Mute)]
        );
    }

    #[test]
    fn run_action_reports_launch_failures() {
        let r = rig_with(RecordingLauncher::failing("cannot start `nope`: not found"));
        let err = r
            .api
            .run_action(&ActionDef::Launch {
                target: "nope".into(),
                args: vec![],
            })
            .unwrap_err();
        assert!(err.contains("cannot start `nope`"), "{err}");
    }

    #[test]
    fn run_action_refuses_pages_and_bad_urls() {
        let r = rig();
        let err = r
            .api
            .run_action(&ActionDef::Page {
                op: deckstudio_core::deck::PageOp::Back,
                target: None,
            })
            .unwrap_err();
        assert_eq!(err, "Page actions only work on the phone.");
        let err = r
            .api
            .run_action(&ActionDef::Url {
                url: "file:///etc/passwd".into(),
            })
            .unwrap_err();
        assert!(err.contains("http"), "{err}");
        assert!(r.launcher.calls().is_empty());
    }

    struct Effects {
        runner: Arc<deckstudio_core::runner::RecordingRunner>,
        power: Arc<deckstudio_core::runner::RecordingPower>,
        brightness: Arc<deckstudio_core::runner::FakeBrightness>,
    }

    /// A rig whose command, power and brightness effects are recorded.
    fn rig_with_effects() -> (Rig, Effects) {
        use deckstudio_core::runner::{FakeBrightness, RecordingPower, RecordingRunner};
        let hub = Arc::new(LiveHub::new());
        let fx = Effects {
            runner: Arc::new(RecordingRunner::new(hub.clone())),
            power: Arc::new(RecordingPower::default()),
            brightness: Arc::new(FakeBrightness::new(true, 50)),
        };
        let mut r = rig();
        r.api = r.api.with_actions(Actions {
            runner: fx.runner.clone(),
            power: fx.power.clone(),
            brightness: fx.brightness.clone(),
            timers: Arc::new(Timers::new(
                Arc::new(SystemClock::new()),
                hub,
                Box::new(|_| {}),
            )),
        });
        (r, fx)
    }

    /// An existing folder on every OS (save_deck checks a command's cwd exists).
    fn tmp_dir() -> String {
        std::env::temp_dir().to_string_lossy().into_owned()
    }

    fn command_button(id: &str) -> ButtonDef {
        button(
            id,
            Face::Glyph { text: "G".into() },
            ActionDef::Command {
                program: "git".into(),
                args: vec!["pull".into()],
                cwd: Some(tmp_dir()),
                confirmed: None,
            },
        )
    }

    #[test]
    fn confirm_command_stores_the_hash_of_the_saved_button() {
        let (r, _) = rig_with_effects();
        r.api
            .save_deck(deck_of(vec![command_button("git")]))
            .unwrap();
        let deck = r.api.confirm_command("git").unwrap();
        let want = command_hash("git", &["pull".to_owned()], Some(tmp_dir().as_str()));
        assert_eq!(want.len(), 64);
        let confirmed = |d: &DeckConfig| match &d.pages[0].buttons[0].action {
            ActionDef::Command { confirmed, .. } => confirmed.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(confirmed(&deck), Some(want.clone()));
        // ...and it is what is stored.
        assert_eq!(confirmed(&r.api.get_deck()), Some(want));
    }

    #[test]
    fn confirm_command_refuses_unknown_and_non_command_buttons() {
        let (r, _) = rig_with_effects();
        r.api
            .save_deck(deck_of(vec![button(
                "t",
                Face::Glyph { text: "T".into() },
                text("hi"),
            )]))
            .unwrap();
        let err = r.api.confirm_command("nope").unwrap_err();
        assert!(err.contains("not saved yet"), "{err}");
        let err = r.api.confirm_command("t").unwrap_err();
        assert!(err.contains("not a command"), "{err}");
    }

    #[test]
    fn editing_a_confirmed_command_needs_a_new_confirmation() {
        let (r, _) = rig_with_effects();
        r.api
            .save_deck(deck_of(vec![command_button("git")]))
            .unwrap();
        let mut deck = r.api.confirm_command("git").unwrap();
        if let ActionDef::Command { args, .. } = &mut deck.pages[0].buttons[0].action {
            args.push("--force".into());
        }
        r.api.save_deck(deck).unwrap();
        let ActionDef::Command {
            program,
            args,
            cwd,
            confirmed,
        } = r.api.get_deck().pages[0].buttons[0].action.clone()
        else {
            panic!()
        };
        // The saved deck still carries the old hash, which no longer matches.
        assert_ne!(
            confirmed,
            Some(command_hash(&program, &args, cwd.as_deref()))
        );
    }

    #[test]
    fn run_action_runs_a_command_only_when_confirmed() {
        let (r, fx) = rig_with_effects();
        let mut action = ActionDef::Command {
            program: "git".into(),
            args: vec!["status".into()],
            cwd: Some(tmp_dir()),
            confirmed: None,
        };
        assert_eq!(
            r.api.run_action(&action).unwrap_err(),
            "Confirm this command first."
        );
        assert!(fx.runner.calls().is_empty());
        if let ActionDef::Command { confirmed, .. } = &mut action {
            *confirmed = Some(command_hash(
                "git",
                &["status".to_owned()],
                Some(tmp_dir().as_str()),
            ));
        }
        r.api.run_action(&action).unwrap();
        let calls = fx.runner.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, "git");
        assert_eq!(calls[0].args, ["status"]);
        assert_eq!(calls[0].cwd.as_deref(), Some(tmp_dir().as_str()));
    }

    #[test]
    fn save_deck_rejects_a_command_folder_that_does_not_exist() {
        let (r, _fx) = rig_with_effects();
        let mut b = command_button("c");
        if let ActionDef::Command { cwd, .. } = &mut b.action {
            *cwd = Some("/no/such/folder-xyz".into());
        }
        assert_eq!(
            r.api.save_deck(deck_of(vec![b])).unwrap_err(),
            "button `c`: the folder does not exist"
        );
    }

    #[test]
    fn try_it_of_a_saved_command_and_timer_uses_the_real_button_id() {
        let (r, fx) = rig_with_effects();
        r.api.save_deck(deck_of(vec![command_button("c")])).unwrap();
        let deck = r.api.confirm_command("c").unwrap();
        let action = deck.pages[0].buttons[0].action.clone();
        r.api.run_action_as(&action, Some("c")).unwrap();
        // Unsaved ids fall back to the test button.
        r.api.run_action_as(&action, Some("nope")).unwrap();
        let ids: Vec<String> = fx
            .runner
            .calls()
            .iter()
            .map(|c| c.button_id.clone())
            .collect();
        assert_eq!(ids, ["c", TEST_BUTTON]);
    }

    #[test]
    fn command_output_is_none_before_any_run() {
        let (r, _) = rig_with_effects();
        assert_eq!(r.api.command_output("git"), None);
        let json = serde_json::to_value(CommandOutput {
            exit_code: 1,
            lines: vec!["boom".into()],
        })
        .unwrap();
        assert_eq!(json, serde_json::json!({"exitCode": 1, "lines": ["boom"]}));
    }

    #[test]
    fn power_runs_only_through_the_confirmed_command() {
        let (r, fx) = rig_with_effects();
        let err = r
            .api
            .run_action(&ActionDef::Power {
                op: PowerOp::Shutdown,
            })
            .unwrap_err();
        assert!(err.contains("Hold"), "{err}");
        assert!(fx.power.calls().is_empty());
        r.api.run_power_confirmed(PowerOp::Sleep).unwrap();
        assert_eq!(fx.power.calls(), [PowerOp::Sleep]);
    }

    #[test]
    fn run_action_monitor_timer_and_brightness() {
        use deckstudio_core::deck::{BrightnessOp, Metric};
        let (r, fx) = rig_with_effects();
        r.api
            .run_action(&ActionDef::Monitor {
                metric: Metric::Cpu,
            })
            .unwrap();
        assert!(matches!(
            r.launcher.calls().as_slice(),
            [LaunchCall::Launch { target, .. }] if target == task_manager()
        ));
        r.api
            .run_action(&ActionDef::Brightness {
                op: BrightnessOp::Down,
            })
            .unwrap();
        assert_eq!(fx.brightness.steps(), [false]);
        r.api.run_action(&ActionDef::Timer { minutes: 25 }).unwrap();
    }

    #[test]
    fn run_action_sound_toggles_on_the_shared_player() {
        let r = rig();
        let hash = r.api.import_sound(&wav_file(&r.dir, "beep.wav")).unwrap();
        let action = ActionDef::Sound {
            hash: hash.clone(),
            volume: 80,
        };
        r.api.run_action(&action).unwrap();
        assert_eq!(r.out.started.load(Ordering::SeqCst), 1);
        // Second press stops it instead of starting another.
        r.api.run_action(&action).unwrap();
        assert_eq!(r.out.started.load(Ordering::SeqCst), 1);
        // Missing file and the empty "Play sound" preset give a readable error.
        let err = r
            .api
            .run_action(&ActionDef::Sound {
                hash: String::new(),
                volume: 100,
            })
            .unwrap_err();
        assert!(err.contains("sound file"), "{err}");
    }

    // -- corrupt deck message, payloads

    #[test]
    fn corrupt_deck_message_is_actionable() {
        let e = StoreError::Corrupt {
            path: PathBuf::from("/cfg/DeckStudio/deck.json"),
            reason: "expected value at line 1 column 1".into(),
        };
        assert_eq!(
            deck_load_message(&e),
            "deck.json is corrupt: expected value at line 1 column 1 — fix or delete the file at /cfg/DeckStudio/deck.json"
        );
    }

    #[test]
    fn corrupt_deck_file_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deck.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let err = DeckStore::load_or_create(path.clone()).err().unwrap();
        let msg = deck_load_message(&err);
        assert!(msg.starts_with("deck.json is corrupt: "), "{msg}");
        assert!(msg.contains(&path.display().to_string()), "{msg}");
        assert_eq!(std::fs::read(&path).unwrap(), b"{ not json");
    }

    #[test]
    fn payloads_use_the_documented_shapes() {
        // What the UI sends for `save_deck({deck})` and `run_action({action})`.
        let deck: DeckConfig = serde_json::from_value(serde_json::json!({
            "version": 1, "home": "main",
            "pages": [{"id": "main", "name": "Main", "parent": null, "rows": 2, "cols": 3,
                "buttons": [{"id": "b", "slot": 1, "label": "B",
                    "face": {"kind": "glyph", "text": "🎵"}, "bg": "#000000", "fg": "#FFFFFF",
                    "mode": "tap", "action": {"type": "sound", "hash": "0123456789abcdef", "volume": 70},
                    "state": null}]}]
        }))
        .unwrap();
        assert!(deck.validate().is_ok());
        let action: ActionDef =
            serde_json::from_value(serde_json::json!({"type": "media", "key": "volUp"})).unwrap();
        assert!(matches!(action, ActionDef::Media { .. }));
        // What the UI receives.
        let icon = BuiltinIcon {
            name: "copy".into(),
            hash: "0123456789abcdef".into(),
        };
        assert_eq!(
            serde_json::to_value(icon).unwrap(),
            serde_json::json!({"name": "copy", "hash": "0123456789abcdef"})
        );
    }

    #[test]
    fn get_deck_returns_the_stored_deck() {
        let r = rig();
        assert_eq!(r.api.get_deck().home, "main");
    }
}
