//! Tauri commands for OBS and the system audio: the connection settings (the password
//! lives in the secret store and is never returned), a connection test, the scene/source
//! lists, the audio status, and the `obs`/`system` actions of "try it" in the editor.
//!
//! The logic is on [`ObsParts`] (no Tauri types) so it is tested against the scripted
//! OBS server and a fake audio device; the commands below only unwrap the app state.

use std::time::Duration;

use deckstudio_audio::AudioError;
use deckstudio_core::deck::{ActionDef, SystemOp};
use deckstudio_core::dispatcher::obs_command;
use deckstudio_core::live::{AudioSnapshot, LiveSnapshot};
use deckstudio_core::obs::{ObsError, ObsStatus};
use deckstudio_core::obs_settings::ObsSettings;
use serde::Serialize;
use tauri::{Emitter, State};
use tokio::sync::watch;

use crate::{Agent, ObsParts};

/// Longest a connection test may take.
const TEST_TIMEOUT: Duration = Duration::from_secs(10);
const NOT_RUNNING: &str = "The DeckStudio agent is not running.";

/// What `get_obs_settings` returns. Never the password, only whether there is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsSettingsView {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub has_password: bool,
    /// The password is in a private file, not the OS secret store (the UI warns).
    pub password_fallback: bool,
    /// Why `obs.json` could not be read: edits stay in memory until it is fixed.
    pub settings_error: Option<String>,
}

/// `test_obs` answer: `{ok: true, version}` or `{ok: false, error}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObsItem {
    pub scene: String,
    pub source: String,
}

/// `obs_lists` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObsListsView {
    pub scenes: Vec<String>,
    pub inputs: Vec<String>,
    pub items: Vec<ObsItem>,
}

/// `audio_status` answer and `audio-status` event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    /// Speakers can be read and set.
    pub available: bool,
    /// The microphone can be read and set.
    pub mic_available: bool,
    pub volume: u8,
    pub muted: bool,
    pub mic_muted: bool,
}

impl From<&AudioSnapshot> for AudioStatus {
    fn from(a: &AudioSnapshot) -> Self {
        Self {
            available: a.available,
            mic_available: a.mic_available,
            volume: a.volume,
            muted: a.muted,
            mic_muted: a.mic_muted,
        }
    }
}

/// `obs_status` answer and `obs-status` event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObsStatusPayload {
    /// `disabled`, `connecting`, `connected`, `authFailed` or `unreachable`.
    pub state: &'static str,
    /// Why OBS cannot be reached (never contains the password).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub fn obs_status_payload(s: &ObsStatus) -> ObsStatusPayload {
    let (state, detail) = match s {
        ObsStatus::Disabled => ("disabled", None),
        ObsStatus::Connecting => ("connecting", None),
        ObsStatus::Connected => ("connected", None),
        ObsStatus::AuthFailed => ("authFailed", None),
        ObsStatus::Unreachable(why) => ("unreachable", Some(why.clone())),
    };
    ObsStatusPayload { state, detail }
}

fn clean_endpoint(host: &str, port: u16) -> Result<(String, u16), String> {
    let host = host.trim();
    if host.is_empty() {
        return Err("Enter the OBS host (for example 127.0.0.1).".to_owned());
    }
    if port == 0 {
        return Err("Enter the OBS port (4455 by default).".to_owned());
    }
    Ok((host.to_owned(), port))
}

impl ObsParts {
    /// Blocking (the secret store may talk to the OS).
    pub fn get_settings(&self) -> ObsSettingsView {
        let s = self.settings.get();
        let has_password = match self.secrets.get() {
            Ok(p) => p.is_some(),
            Err(e) => {
                // The store's errors never contain the password.
                tracing::warn!("cannot read the OBS password store: {e}");
                false
            }
        };
        ObsSettingsView {
            enabled: s.enabled,
            host: s.host,
            port: s.port,
            has_password,
            password_fallback: self.secrets.is_fallback(),
            settings_error: self.settings_error.clone(),
        }
    }

    /// Saving notifies the client, which reconnects with the new settings.
    pub fn save_settings(&self, enabled: bool, host: String, port: u16) -> Result<(), String> {
        if self.settings_error.is_some() {
            return Err(
                "obs.json is corrupt — fix or delete it, then restart DeckStudio".to_owned(),
            );
        }
        let (host, port) = clean_endpoint(&host, port)?;
        self.settings
            .save(ObsSettings {
                enabled,
                host,
                port,
            })
            .map_err(|e| e.to_string())
    }

    /// `None` (or an empty password) removes the stored one. Blocking.
    pub fn set_password(&self, password: Option<String>) -> Result<(), String> {
        let password = password.filter(|p| !p.is_empty());
        self.secrets.set(password.as_deref())?;
        // The settings did not change, so tell the client to try again with the new one.
        self.client.reconnect();
        Ok(())
    }

    /// Tries to connect once. Without `password` the stored one is used. The answer
    /// carries the OBS version or a message that never contains the password.
    pub async fn test(
        &self,
        _enabled: bool,
        host: String,
        port: u16,
        password: Option<String>,
    ) -> TestResult {
        let fail = |error: String| TestResult {
            ok: false,
            version: None,
            error: Some(error),
        };
        let (host, port) = match clean_endpoint(&host, port) {
            Ok(v) => v,
            Err(e) => return fail(e),
        };
        let password = match password {
            Some(p) => Some(p),
            None => {
                let secrets = self.secrets.clone();
                match tokio::task::spawn_blocking(move || secrets.get()).await {
                    Ok(Ok(p)) => p,
                    Ok(Err(e)) => return fail(e),
                    Err(e) => return fail(format!("Background task failed: {e}")),
                }
            }
        };
        let settings = ObsSettings {
            enabled: true,
            host,
            port,
        };
        let attempt = deckstudio_core::obs::ObsClient::test(&settings, password.as_deref());
        match tokio::time::timeout(TEST_TIMEOUT, attempt).await {
            Ok(Ok(version)) => TestResult {
                ok: true,
                version: Some(version),
                error: None,
            },
            Ok(Err(e)) => fail(e.to_string()),
            Err(_) => fail(ObsError::Timeout.to_string()),
        }
    }

    /// Scenes, inputs and scene items of the connected OBS.
    pub async fn lists(&self) -> Result<ObsListsView, String> {
        let l = self.client.lists().await.map_err(|e| e.to_string())?;
        Ok(ObsListsView {
            scenes: l.scenes,
            inputs: l.inputs,
            items: l
                .items
                .into_iter()
                .map(|(scene, source)| ObsItem { scene, source })
                .collect(),
        })
    }

    pub fn audio_status(&self) -> AudioStatus {
        AudioStatus::from(&self.hub.snapshot().audio)
    }

    pub fn obs_status(&self) -> ObsStatusPayload {
        obs_status_payload(&self.client.status().borrow())
    }

    /// Runs an `obs` or `system` action once ("try it"). The answer is the current level
    /// for `system.volume` (which only reads) and `None` otherwise.
    pub async fn run(&self, action: &ActionDef) -> Result<Option<u8>, String> {
        match action {
            ActionDef::Obs { op, scene, source } => {
                let empty = |v: &Option<String>| v.as_deref().is_some_and(str::is_empty);
                if empty(scene) {
                    return Err("Choose a scene first.".to_owned());
                }
                if empty(source) {
                    return Err("Choose a source first.".to_owned());
                }
                let command = obs_command(*op, scene.as_deref(), source.as_deref())
                    .map_err(|e| e.to_string())?;
                self.client
                    .command(command)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(None)
            }
            ActionDef::System { op } => {
                let (audio, hub, op) = (self.audio.clone(), self.hub.clone(), *op);
                tokio::task::spawn_blocking(move || run_system(audio.as_ref(), &hub, op))
                    .await
                    .map_err(|e| format!("Background task failed: {e}"))?
            }
            _ => Err("Not an OBS or system action.".to_owned()),
        }
    }
}

/// Toggles are computed from the value read right now, like the phone's presses; the hub
/// is refreshed at once so the phone follows.
fn run_system(
    audio: &dyn deckstudio_audio::AudioControl,
    hub: &deckstudio_core::live::LiveHub,
    op: SystemOp,
) -> Result<Option<u8>, String> {
    let fail = |e: AudioError| e.to_string();
    let level = match op {
        SystemOp::Mute => {
            let now = audio.muted().map_err(fail)?;
            audio.set_muted(!now).map_err(fail)?;
            None
        }
        SystemOp::MicMute => {
            let now = audio.mic_muted().map_err(fail)?;
            audio.set_mic_muted(!now).map_err(fail)?;
            None
        }
        // The slider moves the volume; running it only reads.
        SystemOp::Volume => Some(audio.volume().map_err(fail)?),
    };
    deckstudio_core::audio_watch::publish_audio(audio, hub);
    Ok(level)
}

/// Calls `emit` with the OBS status after every change.
pub async fn forward_status<F: FnMut(ObsStatusPayload)>(
    mut rx: watch::Receiver<ObsStatus>,
    mut emit: F,
) {
    rx.borrow_and_update();
    while rx.changed().await.is_ok() {
        let payload = obs_status_payload(&rx.borrow_and_update());
        emit(payload);
    }
}

/// Calls `emit` when the audio part of the live state changes (not for OBS changes).
pub async fn forward_audio<F: FnMut(AudioStatus)>(
    mut rx: watch::Receiver<LiveSnapshot>,
    mut emit: F,
) {
    let mut last = AudioStatus::from(&rx.borrow_and_update().audio);
    while rx.changed().await.is_ok() {
        let now = AudioStatus::from(&rx.borrow_and_update().audio);
        if now != last {
            last = now.clone();
            emit(now);
        }
    }
}

/// Starts the `obs-status` and `audio-status` events. Call inside the async runtime.
pub fn spawn_forwarders(app: tauri::AppHandle, obs: &ObsParts) {
    let handle = app.clone();
    tauri::async_runtime::spawn(forward_status(obs.client.status(), move |p| {
        if let Err(e) = handle.emit("obs-status", p) {
            tracing::debug!("cannot emit obs-status: {e}");
        }
    }));
    tauri::async_runtime::spawn(forward_audio(obs.hub.subscribe(), move |a| {
        if let Err(e) = app.emit("audio-status", a) {
            tracing::debug!("cannot emit audio-status: {e}");
        }
    }));
}

// ------------------------------------------------------------- commands

pub(crate) fn parts(agent: &Agent) -> Result<ObsParts, String> {
    agent.obs.clone().ok_or_else(|| {
        agent
            .error
            .clone()
            .unwrap_or_else(|| NOT_RUNNING.to_owned())
    })
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("Background task failed: {e}"))
}

#[tauri::command]
pub async fn get_obs_settings(agent: State<'_, Agent>) -> Result<ObsSettingsView, String> {
    let obs = parts(&agent)?;
    blocking(move || obs.get_settings()).await
}

#[tauri::command]
pub async fn save_obs_settings(
    agent: State<'_, Agent>,
    enabled: bool,
    host: String,
    port: u16,
) -> Result<(), String> {
    let obs = parts(&agent)?;
    blocking(move || obs.save_settings(enabled, host, port)).await?
}

#[tauri::command]
pub async fn set_obs_password(
    agent: State<'_, Agent>,
    password: Option<String>,
) -> Result<(), String> {
    let obs = parts(&agent)?;
    blocking(move || obs.set_password(password)).await?
}

#[tauri::command]
pub async fn test_obs(
    agent: State<'_, Agent>,
    enabled: bool,
    host: String,
    port: u16,
    password: Option<String>,
) -> Result<TestResult, String> {
    let obs = parts(&agent)?;
    Ok(obs.test(enabled, host, port, password).await)
}

#[tauri::command]
pub async fn obs_lists(agent: State<'_, Agent>) -> Result<ObsListsView, String> {
    parts(&agent)?.lists().await
}

#[tauri::command]
pub fn audio_status(agent: State<'_, Agent>) -> Result<AudioStatus, String> {
    Ok(parts(&agent)?.audio_status())
}

#[tauri::command]
pub fn obs_status(agent: State<'_, Agent>) -> Result<ObsStatusPayload, String> {
    Ok(parts(&agent)?.obs_status())
}

#[cfg(test)]
#[path = "../../crates/deckstudio-core/tests/support/fake_obs.rs"]
mod fake_obs;

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use deckstudio_audio::FakeAudio;
    use deckstudio_core::deck::{ActionDef, ObsOp, SystemOp};
    use deckstudio_core::live::{AudioSnapshot, LiveHub};
    use deckstudio_core::obs::{ObsClient, ObsStatus, ObsTiming, Watched};
    use deckstudio_core::obs_settings::{ObsSettings, ObsSettingsStore, SecretStore};
    use tokio::sync::watch;

    use super::fake_obs::FakeObs;
    use super::*;
    use crate::ObsParts;

    const WAIT: Duration = Duration::from_secs(5);

    /// Test-only secret store; can be told to fail.
    #[derive(Default)]
    struct MemorySecrets {
        value: Mutex<Option<String>>,
        fail: Mutex<bool>,
    }

    impl SecretStore for MemorySecrets {
        fn get(&self) -> Result<Option<String>, String> {
            if *self.fail.lock().unwrap() {
                return Err("keychain locked".into());
            }
            Ok(self.value.lock().unwrap().clone())
        }
        fn set(&self, p: Option<&str>) -> Result<(), String> {
            *self.value.lock().unwrap() = p.map(str::to_string);
            Ok(())
        }
        fn is_fallback(&self) -> bool {
            true
        }
    }

    struct Rig {
        fake: FakeObs,
        parts: ObsParts,
        audio: Arc<FakeAudio>,
        secrets: Arc<MemorySecrets>,
        _watched: watch::Sender<Watched>,
    }

    async fn rig(obs_password: Option<&str>, stored: Option<&str>) -> Rig {
        let fake = FakeObs::start(obs_password).await;
        let hub = Arc::new(LiveHub::new());
        let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
            enabled: true,
            host: "127.0.0.1".into(),
            port: fake.addr.port(),
        }));
        let secrets = Arc::new(MemorySecrets::default());
        *secrets.value.lock().unwrap() = stored.map(str::to_string);
        let (watched_tx, watched_rx) = watch::channel(Watched::default());
        let client = ObsClient::spawn_with_timing(
            settings.clone(),
            secrets.clone(),
            hub.clone(),
            watched_rx,
            ObsTiming {
                backoff_base: Duration::from_millis(40),
                backoff_max: Duration::from_millis(160),
                request_timeout: Duration::from_millis(1500),
            },
        );
        let audio = Arc::new(FakeAudio::new());
        Rig {
            fake,
            parts: ObsParts {
                client,
                settings,
                settings_error: None,
                secrets: secrets.clone(),
                hub,
                audio: audio.clone(),
            },
            audio,
            secrets,
            _watched: watched_tx,
        }
    }

    async fn status_is(parts: &ObsParts, want: impl Fn(&ObsStatus) -> bool) {
        let mut rx = parts.client.status();
        tokio::time::timeout(WAIT, rx.wait_for(|s| want(s)))
            .await
            .expect("timed out waiting for the OBS status")
            .unwrap();
    }

    fn obs_action(op: ObsOp, scene: Option<&str>, source: Option<&str>) -> ActionDef {
        ActionDef::Obs {
            op,
            scene: scene.map(str::to_string),
            source: source.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn obs_settings_never_return_password() {
        let r = rig(None, Some("hunter2")).await;
        let view = r.parts.get_settings();
        assert!(view.has_password);
        assert!(view.password_fallback);
        assert_eq!(view.settings_error, None);
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "enabled": true, "host": "127.0.0.1", "port": r.fake.addr.port(),
                "hasPassword": true, "passwordFallback": true, "settingsError": null,
            })
        );
        assert!(!json.to_string().contains("hunter2"));
        // A store that cannot be read: "no password", no password in the answer either.
        *r.secrets.fail.lock().unwrap() = true;
        assert!(!r.parts.get_settings().has_password);
        // The corrupt-file message travels with the settings.
        let mut parts = r.parts.clone();
        parts.settings_error = Some("obs.json is corrupt".into());
        assert_eq!(
            parts.get_settings().settings_error.as_deref(),
            Some("obs.json is corrupt")
        );
    }

    #[tokio::test]
    async fn save_settings_validates_and_stores() {
        let r = rig(None, None).await;
        r.parts
            .save_settings(false, " localhost ".into(), 4456)
            .unwrap();
        let s = r.parts.settings.get();
        assert_eq!(
            (s.enabled, s.host.as_str(), s.port),
            (false, "localhost", 4456)
        );
        assert!(r.parts.save_settings(true, "  ".into(), 4455).is_err());
        assert!(r.parts.save_settings(true, "h".into(), 0).is_err());
        assert_eq!(r.parts.settings.get().host, "localhost");
    }

    #[tokio::test]
    async fn save_settings_refuses_while_obs_json_is_corrupt() {
        let r = rig(None, None).await;
        let mut parts = r.parts.clone();
        parts.settings_error = Some("obs.json is corrupt".into());
        let before = parts.settings.get();
        let err = parts.save_settings(true, "other".into(), 4456).unwrap_err();
        assert_eq!(
            err,
            "obs.json is corrupt — fix or delete it, then restart DeckStudio"
        );
        assert_eq!(parts.settings.get(), before);
    }

    #[tokio::test]
    async fn set_password_stores_clears_and_reconnects() {
        let r = rig(Some("pw"), None).await;
        status_is(&r.parts, |s| *s == ObsStatus::AuthFailed).await;
        r.parts.set_password(Some("pw".into())).unwrap();
        assert_eq!(r.secrets.get().unwrap().as_deref(), Some("pw"));
        status_is(&r.parts, |s| *s == ObsStatus::Connected).await;
        assert!(r.parts.get_settings().has_password);
        r.parts.set_password(None).unwrap();
        assert_eq!(r.secrets.get().unwrap(), None);
        status_is(&r.parts, |s| *s == ObsStatus::AuthFailed).await;
        assert!(!r.parts.get_settings().has_password);
    }

    #[tokio::test]
    async fn test_obs_uses_stored_password_when_absent() {
        let r = rig(Some("pw"), Some("pw")).await;
        let port = r.fake.addr.port();
        let ok = r.parts.test(false, "127.0.0.1".into(), port, None).await;
        assert_eq!(
            serde_json::to_value(&ok).unwrap(),
            serde_json::json!({"ok": true, "version": "30.2.3"})
        );
        // An explicit password wins over the stored one, and is never echoed back.
        let bad = r
            .parts
            .test(false, "127.0.0.1".into(), port, Some("hunter2".into()))
            .await;
        let json = serde_json::to_value(&bad).unwrap();
        assert_eq!(json["ok"], false);
        assert!(!json.to_string().contains("hunter2"), "{json}");
        let good = r
            .parts
            .test(false, "127.0.0.1".into(), port, Some("pw".into()))
            .await;
        assert!(good.ok);
        // Nothing stored and nothing given: OBS asks for a password.
        r.secrets.set(None).unwrap();
        let none = r.parts.test(false, "127.0.0.1".into(), port, None).await;
        assert!(!none.ok);
        // Unreachable host: an error, not a hang.
        let down = r.parts.test(false, "127.0.0.1".into(), 1, None).await;
        assert!(!down.ok && down.error.is_some());
    }

    #[tokio::test]
    async fn obs_lists_maps_and_reports_not_connected() {
        let r = rig(None, None).await;
        r.fake.with(|s| {
            s.scenes = vec!["Main".into(), "Game".into()];
        });
        status_is(&r.parts, |s| *s == ObsStatus::Connected).await;
        let lists = r.parts.lists().await.unwrap();
        assert_eq!(lists.scenes, ["Main", "Game"]);
        let json = serde_json::to_value(&lists).unwrap();
        assert!(json["items"].is_array() && json["inputs"].is_array());
        // Disabled: not connected.
        r.parts
            .settings
            .save(ObsSettings {
                enabled: false,
                ..r.parts.settings.get()
            })
            .unwrap();
        status_is(&r.parts, |s| *s == ObsStatus::Disabled).await;
        assert_eq!(r.parts.lists().await.unwrap_err(), "OBS is not connected");
    }

    #[tokio::test]
    async fn run_action_obs_and_system() {
        let r = rig(None, None).await;
        status_is(&r.parts, |s| *s == ObsStatus::Connected).await;
        // OBS: the command reaches the (fake) server.
        let out = r
            .parts
            .run(&obs_action(ObsOp::SetScene, Some("Game"), None))
            .await
            .unwrap();
        assert_eq!(out, None);
        assert!(
            r.fake
                .requests()
                .iter()
                .any(|(t, d)| t == "SetCurrentProgramScene" && d["sceneName"] == "Game"),
            "{:?}",
            r.fake.requests()
        );
        // A template that was never filled in says so instead of asking OBS.
        let err = r
            .parts
            .run(&obs_action(ObsOp::SetScene, Some(""), None))
            .await
            .unwrap_err();
        assert!(err.to_lowercase().contains("scene"), "{err}");
        // System: mute toggles and the hub follows at once.
        r.parts
            .run(&ActionDef::System { op: SystemOp::Mute })
            .await
            .unwrap();
        assert_eq!(r.audio.last_set_muted(), Some(true));
        assert!(r.parts.hub.snapshot().audio.muted);
        r.parts
            .run(&ActionDef::System {
                op: SystemOp::MicMute,
            })
            .await
            .unwrap();
        assert_eq!(r.audio.last_set_mic_muted(), Some(true));
        assert!(r.parts.hub.snapshot().audio.mic_muted);
        // Volume only reads: it answers the level and sets nothing.
        let level = r
            .parts
            .run(&ActionDef::System {
                op: SystemOp::Volume,
            })
            .await
            .unwrap();
        assert_eq!(level, Some(50));
        assert_eq!(r.audio.last_set_volume(), None);
        // A failing device is an error message.
        r.audio.set_fail(true);
        let err = r
            .parts
            .run(&ActionDef::System { op: SystemOp::Mute })
            .await
            .unwrap_err();
        assert!(!err.is_empty());
    }

    #[tokio::test]
    async fn run_action_obs_when_not_connected() {
        let r = rig(Some("pw"), None).await;
        status_is(&r.parts, |s| *s == ObsStatus::AuthFailed).await;
        let err = r
            .parts
            .run(&obs_action(ObsOp::ToggleRecord, None, None))
            .await
            .unwrap_err();
        assert_eq!(err, "OBS is not connected");
    }

    #[test]
    fn audio_status_shape() {
        let s = AudioStatus::from(&AudioSnapshot {
            available: true,
            mic_available: false,
            volume: 40,
            muted: true,
            mic_muted: false,
        });
        assert_eq!(
            serde_json::to_value(s).unwrap(),
            serde_json::json!({
                "available": true, "micAvailable": false,
                "volume": 40, "muted": true, "micMuted": false
            })
        );
    }

    #[test]
    fn obs_status_payloads() {
        let p = |s: ObsStatus| serde_json::to_value(obs_status_payload(&s)).unwrap();
        assert_eq!(
            p(ObsStatus::Disabled),
            serde_json::json!({"state": "disabled"})
        );
        assert_eq!(
            p(ObsStatus::Connecting),
            serde_json::json!({"state": "connecting"})
        );
        assert_eq!(
            p(ObsStatus::Connected),
            serde_json::json!({"state": "connected"})
        );
        assert_eq!(
            p(ObsStatus::AuthFailed),
            serde_json::json!({"state": "authFailed"})
        );
        assert_eq!(
            p(ObsStatus::Unreachable("connection refused".into())),
            serde_json::json!({"state": "unreachable", "detail": "connection refused"})
        );
    }

    #[tokio::test]
    async fn audio_event_only_when_the_audio_part_changes() {
        let hub = Arc::new(LiveHub::new());
        let seen = Arc::new(Mutex::new(Vec::<AudioStatus>::new()));
        let task = {
            let (rx, seen) = (hub.subscribe(), seen.clone());
            tokio::spawn(forward_audio(rx, move |a| seen.lock().unwrap().push(a)))
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        // OBS changes do not count.
        hub.update_obs(|o| o.recording = true);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(seen.lock().unwrap().is_empty());
        hub.update_audio(AudioSnapshot {
            available: true,
            volume: 30,
            ..AudioSnapshot::default()
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        hub.update_obs(|o| o.streaming = true);
        tokio::time::sleep(Duration::from_millis(50)).await;
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].volume, 30);
        task.abort();
    }

    #[tokio::test]
    async fn status_forwarder_emits_every_change() {
        let (tx, rx) = watch::channel(ObsStatus::Disabled);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let task = {
            let seen = seen.clone();
            tokio::spawn(forward_status(rx, move |p: ObsStatusPayload| {
                seen.lock().unwrap().push(p.state);
            }))
        };
        tokio::time::sleep(Duration::from_millis(50)).await; // let the forwarder start
        tx.send(ObsStatus::Connecting).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        tx.send(ObsStatus::Connected).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(*seen.lock().unwrap(), ["connecting", "connected"]);
        task.abort();
    }
}
