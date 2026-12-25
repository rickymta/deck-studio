//! Turns button press/release events into input-backend, launcher and sound calls.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use deckstudio_audio::AudioControl;
use deckstudio_sound::{SoundPlayer, SoundStore};
use thiserror::Error;

use crate::deck::{
    ActionDef, BrightnessOp, ButtonDef, DeckConfig, MediaKey, ObsOp, PageOp, SystemOp, command_hash,
};
use crate::deck_store::DeckStore;
use crate::input::{InputBackend, InputError};
use crate::keys::{Chord, Key, parse_chord};
pub use crate::launcher::{Launcher, SystemLauncher};
use crate::live::{LiveHub, live_view};
use crate::obs::{ObsClient, ObsCommand};
pub use crate::protocol::ButtonMode;
use crate::protocol::MediaCmd;
use crate::runner::{
    BrightnessControl, CommandRunner, NoBrightness, NoPower, NoRunner, PowerControl,
};
use crate::timers::{Clock, SystemClock, Timers};

/// How long a `confirm` button must be held before its release runs the action.
pub const CONFIRM_HOLD_MS: u64 = 1500;

/// Sends commands to OBS. Called from the blocking pool (the dispatcher never runs on an
/// async worker), so an implementation may block.
pub trait ObsControl: Send + Sync {
    fn command(&self, c: ObsCommand) -> Result<(), String>;
}

/// Test/support double: an [`ObsControl`] for when OBS is not wired in; every command fails.
pub struct NoObs;

impl ObsControl for NoObs {
    fn command(&self, _: ObsCommand) -> Result<(), String> {
        Err("OBS is not connected".into())
    }
}

/// The real [`ObsControl`]: runs the client's async `command` on a tokio runtime.
/// `command` must be called from a thread that is not a runtime worker (the blocking
/// pool is fine), because it blocks on the runtime handle.
pub struct ObsClientControl {
    client: Arc<ObsClient>,
    handle: tokio::runtime::Handle,
}

impl ObsClientControl {
    pub fn new(client: Arc<ObsClient>, handle: tokio::runtime::Handle) -> Self {
        Self { client, handle }
    }
}

impl ObsControl for ObsClientControl {
    fn command(&self, c: ObsCommand) -> Result<(), String> {
        self.handle
            .block_on(self.client.command(c))
            .map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DispatchError {
    #[error("unknown button `{0}`")]
    UnknownButton(String),
    #[error(transparent)]
    Input(#[from] InputError),
    /// A media key could not be sent (e.g. unsupported on macOS).
    #[error("{0}")]
    Media(InputError),
    #[error("{0}")]
    Launch(String),
    #[error("{0}")]
    Sound(String),
    #[error("OBS: {0}")]
    Obs(String),
    #[error("system audio: {0}")]
    System(String),
    #[error("command: {0}")]
    Command(String),
    #[error("power: {0}")]
    Power(String),
    #[error("brightness: {0}")]
    Brightness(String),
    /// A well-formed message that makes no sense for this button.
    #[error("{0}")]
    BadMessage(String),
}

/// What the session must do after a `release`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nav {
    Stay,
    /// The session now shows this page: send its layout.
    Goto(String),
}

/// Per-connection state: current page, pressed buttons and chords currently held down.
#[derive(Debug, Default)]
pub struct DeviceSession {
    /// Page this session shows. Empty or unknown means `home` (resolved on first use).
    pub page_id: String,
    /// The page the phone's slide starts on (its last `deckPage`); `None` means `home`.
    pub root: Option<String>,
    pressed: HashSet<String>,
    /// Held chords in press order.
    held: Vec<(String, Chord)>,
    /// `confirm` buttons being held: button id -> agent clock (ms) at the press.
    confirm_since: HashMap<String, u64>,
}

impl DeviceSession {
    /// A session that starts on `home`.
    pub fn new(home: &str) -> Self {
        Self {
            page_id: home.to_owned(),
            ..Self::default()
        }
    }
}

/// The effects behind `command`, `power`, `brightness` and `timer` buttons.
#[derive(Clone)]
pub struct Actions {
    pub runner: Arc<dyn CommandRunner>,
    pub power: Arc<dyn PowerControl>,
    pub brightness: Arc<dyn BrightnessControl>,
    pub timers: Arc<Timers>,
}

pub struct Dispatcher {
    deck: Arc<DeckStore>,
    backend: Arc<dyn InputBackend>,
    launcher: Arc<dyn Launcher>,
    sounds: Arc<SoundPlayer>,
    sound_store: Arc<SoundStore>,
    obs: Arc<dyn ObsControl>,
    audio: Arc<dyn AudioControl>,
    hub: Arc<LiveHub>,
    runner: Arc<dyn CommandRunner>,
    power: Arc<dyn PowerControl>,
    brightness: Arc<dyn BrightnessControl>,
    timers: Arc<Timers>,
    clock: Arc<dyn Clock>,
}

impl Dispatcher {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        deck: Arc<DeckStore>,
        backend: Arc<dyn InputBackend>,
        launcher: Arc<dyn Launcher>,
        sounds: Arc<SoundPlayer>,
        sound_store: Arc<SoundStore>,
        obs: Arc<dyn ObsControl>,
        audio: Arc<dyn AudioControl>,
        hub: Arc<LiveHub>,
    ) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
        Self {
            deck,
            backend,
            launcher,
            sounds,
            sound_store,
            obs,
            audio,
            timers: Arc::new(Timers::new(clock.clone(), hub.clone(), Box::new(|_| {}))),
            hub,
            runner: Arc::new(NoRunner),
            power: Arc::new(NoPower),
            brightness: Arc::new(NoBrightness),
            clock,
        }
    }

    /// Installs `a` in place of the defaults (used while the agent state is being built).
    pub fn install(&mut self, a: Actions) {
        self.runner = a.runner;
        self.power = a.power;
        self.brightness = a.brightness;
        self.timers = a.timers;
    }

    /// Runs `command` buttons with `runner` (default: none, every start fails).
    #[must_use]
    pub fn with_runner(mut self, runner: Arc<dyn CommandRunner>) -> Self {
        self.runner = runner;
        self
    }

    #[must_use]
    pub fn with_power(mut self, power: Arc<dyn PowerControl>) -> Self {
        self.power = power;
        self
    }

    #[must_use]
    pub fn with_brightness(mut self, brightness: Arc<dyn BrightnessControl>) -> Self {
        self.brightness = brightness;
        self
    }

    /// The timers `timer` buttons toggle (default: a private set nobody ticks).
    #[must_use]
    pub fn with_timers(mut self, timers: Arc<Timers>) -> Self {
        self.timers = timers;
        self
    }

    /// The clock that measures `confirm` holds (default: the system clock).
    #[must_use]
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Points the session at `home` when its page no longer exists; returns the deck snapshot
    /// (without what belongs to a plugin that is off).
    pub fn sync_page(&self, s: &mut DeviceSession) -> DeckConfig {
        let deck = self.deck.visible();
        if deck.page(&s.page_id).is_none() {
            s.page_id.clone_from(&deck.home);
        }
        deck
    }

    /// Moves the session to the page a slide of the phone starts on; `home` when it is absent
    /// or no longer exists.
    pub fn show_page(&self, s: &mut DeviceSession, page_id: Option<String>) -> Nav {
        s.page_id = page_id.clone().unwrap_or_default();
        s.root = page_id;
        self.sync_page(s);
        Nav::Goto(s.page_id.clone())
    }

    /// Resolves the button for an event, or `None` when the event is for a page the
    /// session is no longer on (stale: ignored without error).
    fn target(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
    ) -> Result<Option<(DeckConfig, ButtonDef)>, DispatchError> {
        let deck = self.sync_page(s);
        if page_id.is_some_and(|p| p != s.page_id) {
            return Ok(None);
        }
        let button = deck
            .find_button(&s.page_id, button_id)
            .cloned()
            .ok_or_else(|| DispatchError::UnknownButton(button_id.to_owned()))?;
        Ok(Some((deck, button)))
    }

    /// The agent clock (ms) used to time `confirm` holds. A session stamps each input
    /// message with it when the message ARRIVES and passes the stamp to
    /// [`Dispatcher::press_at`] / [`Dispatcher::release_at`], so a release that waited in
    /// the queue behind a slow action is not measured as a long hold.
    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    pub fn press(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
    ) -> Result<(), DispatchError> {
        self.press_at(s, page_id, button_id, self.now_ms())
    }

    /// [`Dispatcher::press`] for a message that arrived at `at_ms` ([`Dispatcher::now_ms`]).
    pub fn press_at(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
        at_ms: u64,
    ) -> Result<(), DispatchError> {
        let Some((_, button)) = self.target(s, page_id, button_id)? else {
            return Ok(());
        };
        if !s.pressed.insert(button.id.clone()) {
            return Ok(());
        }
        if button.mode == ButtonMode::Confirm {
            s.confirm_since.insert(button.id.clone(), at_ms);
        }
        if let (ButtonMode::Hold, ActionDef::Hotkey { chord }) = (button.mode, &button.action) {
            let chord = chord_of(chord)?;
            // Record before sending so a mid-chord failure still gets released.
            s.held.push((button.id.clone(), chord.clone()));
            for m in &chord.modifiers {
                self.backend.key_down(*m)?;
            }
            self.backend.key_down(chord.key)?;
        }
        Ok(())
    }

    pub fn release(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
    ) -> Result<Nav, DispatchError> {
        self.release_at(s, page_id, button_id, self.now_ms())
    }

    /// [`Dispatcher::release`] for a message that arrived at `at_ms`.
    pub fn release_at(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
        at_ms: u64,
    ) -> Result<Nav, DispatchError> {
        let Some((deck, button)) = self.target(s, page_id, button_id)? else {
            return Ok(Nav::Stay);
        };
        if !s.pressed.remove(&button.id) {
            return Ok(Nav::Stay);
        }
        // `confirm`: the agent's own clock decides, never the phone. No recorded press
        // (e.g. the mode was edited meanwhile) means it does not run.
        let held_since = s.confirm_since.remove(&button.id);
        if button.mode == ButtonMode::Confirm
            && !held_since.is_some_and(|t| at_ms.saturating_sub(t) >= CONFIRM_HOLD_MS)
        {
            return Ok(Nav::Stay);
        }
        // Only buttons whose own action is obs/system go dark with their backend; any other
        // button with an `obs.*` state source is display-only and still runs its action.
        if matches!(
            button.action,
            ActionDef::Obs { .. } | ActionDef::System { .. } | ActionDef::Brightness { .. }
        ) && live_view(&button, &self.hub.snapshot()).unavailable
        {
            return Ok(Nav::Stay);
        }
        match (button.mode, &button.action) {
            (ButtonMode::Hold, ActionDef::Hotkey { .. }) => {
                if let Some(i) = s.held.iter().position(|(id, _)| *id == button.id) {
                    let (_, chord) = s.held.remove(i);
                    self.release_chord(&chord)?;
                }
            }
            (_, ActionDef::Hotkey { chord }) => {
                let chord = chord_of(chord)?;
                self.press_chord(&chord)?;
                self.release_chord(&chord)?;
            }
            (_, ActionDef::Text { text }) => self.backend.type_text(text)?,
            (_, ActionDef::Launch { target, args }) => {
                self.launcher
                    .launch(target, args)
                    .map_err(DispatchError::Launch)?;
            }
            (_, ActionDef::Url { url }) => {
                self.launcher.open_url(url).map_err(DispatchError::Launch)?;
            }
            (_, ActionDef::Media { key }) => {
                self.press_media(*key)?;
            }
            (_, ActionDef::Sound { hash, volume }) => {
                let path = self
                    .sound_store
                    .path(hash)
                    .ok_or_else(|| DispatchError::Sound("the sound file is missing".into()))?;
                self.sounds
                    .toggle(&button.id, &path, *volume)
                    .map_err(|e| DispatchError::Sound(e.to_string()))?;
            }
            (_, ActionDef::Obs { op, scene, source }) => {
                let cmd = obs_command(*op, scene.as_deref(), source.as_deref())?;
                self.obs.command(cmd).map_err(DispatchError::Obs)?;
            }
            (_, ActionDef::System { op }) => self.run_system(*op)?,
            (
                _,
                ActionDef::Command {
                    program,
                    args,
                    cwd,
                    confirmed,
                },
            ) => {
                // Only a command the user confirmed in the desktop app runs; any edit to
                // program, args or cwd changes the hash.
                let expected = command_hash(program, args, cwd.as_deref());
                if confirmed.as_deref() != Some(expected.as_str()) {
                    return Err(DispatchError::Command(format!(
                        "button `{}` runs a command that was not confirmed",
                        button.id
                    )));
                }
                self.runner
                    .start(&button.id, program, args, cwd.as_deref())
                    .map_err(DispatchError::Command)?;
            }
            (_, ActionDef::Power { op }) => {
                // Validation ties `power` to `confirm`; never run it any other way.
                if button.mode != ButtonMode::Confirm {
                    return Err(DispatchError::Power(
                        "a power button must use the confirm mode".into(),
                    ));
                }
                self.power.run(*op).map_err(DispatchError::Power)?;
            }
            (_, ActionDef::Monitor { .. }) => {
                self.launcher
                    .launch(task_manager(), &[])
                    .map_err(DispatchError::Launch)?;
            }
            (_, ActionDef::Timer { minutes }) => {
                self.timers.toggle(&button.id, *minutes);
            }
            (_, ActionDef::Brightness { op }) => {
                self.brightness
                    .step(matches!(op, BrightnessOp::Up))
                    .map_err(DispatchError::Brightness)?;
            }
            (_, ActionDef::Page { op, target }) => {
                let dest = match op {
                    PageOp::Goto | PageOp::Open => target.clone(),
                    PageOp::Back => deck.page(&s.page_id).and_then(|p| p.parent.clone()),
                };
                return Ok(match dest.filter(|d| deck.page(d).is_some()) {
                    Some(dest) => {
                        s.page_id.clone_from(&dest);
                        Nav::Goto(dest)
                    }
                    None => Nav::Stay,
                });
            }
        }
        Ok(Nav::Stay)
    }

    /// Presses the media key a `mediaCmd` stands for.
    pub fn media_cmd(&self, cmd: MediaCmd) -> Result<(), DispatchError> {
        self.press_media(match cmd {
            MediaCmd::PlayPause => MediaKey::PlayPause,
            MediaCmd::Next => MediaKey::Next,
            MediaCmd::Prev => MediaKey::Prev,
        })
    }

    fn press_media(&self, key: MediaKey) -> Result<(), DispatchError> {
        self.backend.media(key).map_err(DispatchError::Media)
    }

    /// A slider moved to `value` (0-100; more is clamped). A stale page is ignored.
    pub fn set_level(
        &self,
        s: &mut DeviceSession,
        page_id: Option<&str>,
        button_id: &str,
        value: u8,
    ) -> Result<(), DispatchError> {
        let Some((_, button)) = self.target(s, page_id, button_id)? else {
            return Ok(());
        };
        if button.mode != ButtonMode::Slider
            || !matches!(
                button.action,
                ActionDef::System {
                    op: SystemOp::Volume
                }
            )
        {
            return Err(DispatchError::BadMessage(
                "that button has no slider".into(),
            ));
        }
        if live_view(&button, &self.hub.snapshot()).unavailable {
            return Ok(());
        }
        let value = value.min(100);
        self.audio
            .set_volume(value)
            .map_err(|e| self.audio_err(&e, false))?;
        // No read-back: a drag sends many of these. The watcher corrects any drift.
        let mut audio = self.hub.snapshot().audio;
        audio.volume = value;
        self.hub.update_audio(audio);
        Ok(())
    }

    /// Runs a `system` action: toggles are computed from the value read right now.
    fn run_system(&self, op: SystemOp) -> Result<(), DispatchError> {
        // Two phones pressing mute at once may both read the same value and both set the
        // opposite one: the result is a single toggle, which is benign.
        let fail = |e: deckstudio_audio::AudioError| self.audio_err(&e, false);
        let fail_mic = |e: deckstudio_audio::AudioError| self.audio_err(&e, true);
        match op {
            SystemOp::Mute => {
                let now = self.audio.muted().map_err(fail)?;
                self.audio.set_muted(!now).map_err(fail)?;
            }
            SystemOp::MicMute => {
                let now = self.audio.mic_muted().map_err(fail_mic)?;
                self.audio.set_mic_muted(!now).map_err(fail_mic)?;
            }
            // Volume is a slider: it moves by `setLevel`, a tap does nothing.
            SystemOp::Volume => return Ok(()),
        }
        self.publish_audio();
        Ok(())
    }

    /// Turns a failed audio call into an error; a device that is gone also darkens the
    /// audio buttons at once (a plain backend error only gets reported). `mic` says which
    /// part failed: a mic error never darkens the speaker buttons, nor the reverse.
    fn audio_err(&self, e: &deckstudio_audio::AudioError, mic: bool) -> DispatchError {
        if matches!(
            e,
            deckstudio_audio::AudioError::NoDevice | deckstudio_audio::AudioError::Unsupported
        ) {
            let mut audio = self.hub.snapshot().audio;
            if mic {
                audio.mic_available = false;
                audio.mic_muted = false;
            } else {
                audio.available = false;
                audio.volume = 0;
                audio.muted = false;
            }
            self.hub.update_audio(audio);
        }
        DispatchError::System(e.to_string())
    }

    /// Reads the audio state back and puts it in the hub at once (the watcher's next read
    /// would be up to 500 ms later).
    fn publish_audio(&self) {
        crate::audio_watch::publish_audio(self.audio.as_ref(), &self.hub);
    }

    /// Drops a press that turned out to be a swipe: a tap button runs nothing, a hold button
    /// releases its key. Unknown, stale or idle buttons are ignored.
    pub fn cancel(&self, s: &mut DeviceSession, page_id: Option<&str>, button_id: &str) {
        let Ok(Some((_, button))) = self.target(s, page_id, button_id) else {
            return;
        };
        if !s.pressed.remove(&button.id) {
            return;
        }
        s.confirm_since.remove(&button.id);
        if let Some(i) = s.held.iter().position(|(id, _)| *id == button.id) {
            let (_, chord) = s.held.remove(i);
            if let Err(e) = self.release_chord(&chord) {
                tracing::warn!("cancel: releasing held chord for `{button_id}` failed: {e}");
            }
        }
    }

    /// Lets go of every held chord and forgets all pressed buttons (best effort).
    pub fn release_all(&self, s: &mut DeviceSession) {
        // Most recently pressed chord first. Modifiers shared by two held chords are not
        // reference-counted: releasing one chord releases the shared modifier (known limitation).
        for (_, chord) in s.held.drain(..).rev() {
            let _ = self.release_chord(&chord);
        }
        s.pressed.clear();
        s.confirm_since.clear();
    }

    /// Presses modifiers then the key. If any `key_down` fails, keys already down are
    /// released in reverse order before the first error is returned.
    fn press_chord(&self, chord: &Chord) -> Result<(), InputError> {
        let mut down: Vec<Key> = Vec::with_capacity(chord.modifiers.len() + 1);
        for k in chord.modifiers.iter().copied().chain([chord.key]) {
            if let Err(e) = self.backend.key_down(k) {
                for d in down.into_iter().rev() {
                    let _ = self.backend.key_up(d);
                }
                return Err(e);
            }
            down.push(k);
        }
        Ok(())
    }

    /// `key_up(key)` then modifiers in reverse order; keeps going past errors.
    fn release_chord(&self, chord: &Chord) -> Result<(), InputError> {
        let mut result = self.backend.key_up(chord.key);
        for m in chord.modifiers.iter().rev() {
            let r = self.backend.key_up(*m);
            if result.is_ok() {
                result = r;
            }
        }
        result
    }
}

/// The program that shows the computer's load, opened by a `monitor` button.
pub fn task_manager() -> &'static str {
    if cfg!(windows) {
        "taskmgr.exe"
    } else if cfg!(target_os = "macos") {
        "Activity Monitor.app"
    } else {
        "gnome-system-monitor"
    }
}

/// The OBS command a button's `obs` action stands for (its scene/source must be set).
pub fn obs_command(
    op: ObsOp,
    scene: Option<&str>,
    source: Option<&str>,
) -> Result<ObsCommand, DispatchError> {
    let need = |v: Option<&str>, what: &str| {
        v.map(str::to_owned)
            .ok_or_else(|| DispatchError::Obs(format!("the button has no {what}")))
    };
    Ok(match op {
        ObsOp::SetScene => ObsCommand::SetScene(need(scene, "scene")?),
        ObsOp::ToggleRecord => ObsCommand::ToggleRecord,
        ObsOp::ToggleStream => ObsCommand::ToggleStream,
        ObsOp::ToggleMute => ObsCommand::ToggleMute(need(source, "source")?),
        ObsOp::ToggleSource => ObsCommand::ToggleSource {
            scene: need(scene, "scene")?,
            source: need(source, "source")?,
        },
    })
}

/// Deck files are validated on load and save, so a bad chord here is a bug; still no panic.
fn chord_of(text: &str) -> Result<Chord, InputError> {
    parse_chord(text).map_err(|e| InputError::Backend(format!("invalid hotkey `{text}`: {e}")))
}
