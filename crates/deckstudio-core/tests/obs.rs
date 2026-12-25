//! ObsClient against a scripted obs-websocket v5 server.

#[path = "support/fake_obs.rs"]
mod fake_obs;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use deckstudio_core::deck::{ActionDef, ButtonDef, DeckConfig, Face, ObsOp, PageConfig, StateDef};
use deckstudio_core::live::{LiveHub, LiveSnapshot};
use deckstudio_core::obs::{
    ObsClient, ObsCommand, ObsError, ObsStatus, ObsTiming, Watched, watched_from,
};
use deckstudio_core::obs_settings::{FileSecretStore, ObsSettings, ObsSettingsStore, SecretStore};
use deckstudio_core::protocol::ButtonMode;
use fake_obs::{FakeObs, Item, expected_auth};
use serde_json::json;
use tokio::sync::watch;

const WAIT: Duration = Duration::from_secs(5);

/// Test-only secret store.
#[derive(Default)]
struct MemorySecretStore(Mutex<Option<String>>);

impl MemorySecretStore {
    fn new(p: Option<&str>) -> Self {
        Self(Mutex::new(p.map(str::to_string)))
    }
}

impl std::fmt::Debug for MemorySecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MemorySecretStore(***)")
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set(&self, p: Option<&str>) -> Result<(), String> {
        *self.0.lock().unwrap() = p.map(str::to_string);
        Ok(())
    }
    fn is_fallback(&self) -> bool {
        true
    }
}

fn fast() -> ObsTiming {
    ObsTiming {
        backoff_base: Duration::from_millis(40),
        backoff_max: Duration::from_millis(160),
        request_timeout: Duration::from_millis(1500),
    }
}

struct Rig {
    fake: FakeObs,
    hub: Arc<LiveHub>,
    settings: Arc<ObsSettingsStore>,
    secrets: Arc<MemorySecretStore>,
    watched_tx: watch::Sender<Watched>,
    client: Arc<ObsClient>,
}

impl Rig {
    async fn start(password: Option<&str>, client_password: Option<&str>, watched: Watched) -> Rig {
        Self::start_with(password, client_password, watched, fast()).await
    }

    async fn start_with(
        password: Option<&str>,
        client_password: Option<&str>,
        watched: Watched,
        timing: ObsTiming,
    ) -> Rig {
        let fake = FakeObs::start(password).await;
        let hub = Arc::new(LiveHub::new());
        let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
            enabled: true,
            host: "127.0.0.1".into(),
            port: fake.addr.port(),
        }));
        let secrets = Arc::new(MemorySecretStore::new(client_password));
        let (watched_tx, watched_rx) = watch::channel(watched);
        let client = ObsClient::spawn_with_timing(
            settings.clone(),
            secrets.clone(),
            hub.clone(),
            watched_rx,
            timing,
        );
        Rig {
            fake,
            hub,
            settings,
            secrets,
            watched_tx,
            client,
        }
    }

    async fn until(&self, pred: impl Fn(&LiveSnapshot) -> bool) -> LiveSnapshot {
        let mut rx = self.hub.subscribe();
        tokio::time::timeout(WAIT, rx.wait_for(|s| pred(s)))
            .await
            .expect("timed out waiting for hub state")
            .unwrap()
            .clone()
    }

    async fn connected(&self) -> LiveSnapshot {
        self.until(|s| s.obs.connected).await
    }

    async fn status_is(&self, want: impl Fn(&ObsStatus) -> bool) -> ObsStatus {
        let mut rx = self.client.status();
        tokio::time::timeout(WAIT, rx.wait_for(|s| want(s)))
            .await
            .expect("timed out waiting for status")
            .unwrap()
            .clone()
    }
}

fn watched(muted: &[&str], visible: &[(&str, &str)]) -> Watched {
    Watched {
        muted: muted.iter().map(|s| s.to_string()).collect(),
        visible: visible
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    }
}

fn item(scene: &str, source: &str, id: i64, enabled: bool) -> Item {
    Item {
        scene: scene.into(),
        source: source.into(),
        id,
        enabled,
    }
}

#[tokio::test]
async fn identifies_without_auth() {
    let r = Rig::start(None, None, Watched::default()).await;
    r.connected().await;
    let ids = r.fake.state.lock().unwrap().identifies.clone();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0]["rpcVersion"], 1);
    assert!(ids[0].get("authentication").is_none());
    // Scenes | Inputs | Outputs | SceneItems
    assert_eq!(
        ids[0]["eventSubscriptions"],
        (1 << 2) | (1 << 3) | (1 << 6) | (1 << 7)
    );
    assert_eq!(ids[0]["eventSubscriptions"], 204);
    assert_eq!(*r.client.status().borrow(), ObsStatus::Connected);
}

#[tokio::test]
async fn identifies_with_auth_using_v5_formula() {
    let r = Rig::start(Some("pa55:word/é"), Some("pa55:word/é"), Watched::default()).await;
    r.connected().await;
    let ids = r.fake.state.lock().unwrap().identifies.clone();
    assert_eq!(
        ids[0]["authentication"],
        expected_auth("pa55:word/é", fake_obs::SALT, fake_obs::CHALLENGE)
    );
}

#[tokio::test]
async fn wrong_password_reports_auth_failed() {
    let r = Rig::start(Some("right"), Some("wrong"), Watched::default()).await;
    assert_eq!(
        r.status_is(|s| *s == ObsStatus::AuthFailed).await,
        ObsStatus::AuthFailed
    );
    assert!(!r.hub.snapshot().obs.connected);
    // Fixing the password and nudging the client recovers.
    r.secrets.set(Some("right")).unwrap();
    r.client.reconnect();
    r.connected().await;
    assert_eq!(*r.client.status().borrow(), ObsStatus::Connected);
}

#[tokio::test]
async fn missing_password_reports_auth_failed() {
    let r = Rig::start(Some("right"), None, Watched::default()).await;
    r.status_is(|s| *s == ObsStatus::AuthFailed).await;
}

#[tokio::test]
async fn initial_state_fetched_after_identify() {
    let fake = FakeObs::start(None).await;
    fake.with(|s| {
        s.recording = true;
        s.streaming = true;
        s.scene = "Game".into();
        s.muted.insert("Mic".into(), true);
        s.muted.insert("Music".into(), false);
        s.items.push(item("Main", "Cam", 7, true));
        s.items.push(item("Main", "Logo", 8, false));
    });
    let hub = Arc::new(LiveHub::new());
    let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
        enabled: true,
        host: "127.0.0.1".into(),
        port: fake.addr.port(),
    }));
    let (_tx, rx) = watch::channel(watched(
        &["Mic", "Music", "Gone"],
        &[("Main", "Cam"), ("Main", "Logo"), ("Main", "Missing")],
    ));
    let _client = ObsClient::spawn_with_timing(
        settings,
        Arc::new(MemorySecretStore::new(None)),
        hub.clone(),
        rx,
        fast(),
    );
    let mut sub = hub.subscribe();
    let snap = tokio::time::timeout(WAIT, sub.wait_for(|s| s.obs.connected))
        .await
        .unwrap()
        .unwrap()
        .clone();
    // Connected is published only together with the full state.
    assert!(snap.obs.recording && snap.obs.streaming);
    assert_eq!(snap.obs.scene.as_deref(), Some("Game"));
    assert_eq!(snap.obs.muted.get("Mic"), Some(&true));
    assert_eq!(snap.obs.muted.get("Music"), Some(&false));
    assert_eq!(snap.obs.muted.get("Gone"), None);
    let vis = |a: &str, b: &str| {
        snap.obs
            .visible
            .get(&(a.to_string(), b.to_string()))
            .copied()
    };
    assert_eq!(vis("Main", "Cam"), Some(true));
    assert_eq!(vis("Main", "Logo"), Some(false));
    assert_eq!(vis("Main", "Missing"), None);
}

#[tokio::test]
async fn events_update_hub() {
    let r = Rig::start(None, None, watched(&["Mic"], &[("Main", "Cam")])).await;
    r.fake.with(|s| {
        s.muted.insert("Mic".into(), false);
        s.items.push(item("Main", "Cam", 7, false));
    });
    // Watched set changes after connect (state not yet known): refetched.
    r.connected().await;
    r.watched_tx.send_modify(|_| {});
    r.until(|s| s.obs.muted.get("Mic") == Some(&false)).await;

    r.fake.event(
        "RecordStateChanged",
        json!({"outputActive": true, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED"}),
    );
    r.until(|s| s.obs.recording).await;
    r.fake
        .event("StreamStateChanged", json!({"outputActive": true}));
    r.until(|s| s.obs.streaming).await;
    r.fake.event(
        "CurrentProgramSceneChanged",
        json!({"sceneName": "Scene: 2/é"}),
    );
    r.until(|s| s.obs.scene.as_deref() == Some("Scene: 2/é"))
        .await;
    r.fake.event(
        "InputMuteStateChanged",
        json!({"inputName": "Mic", "inputMuted": true}),
    );
    r.until(|s| s.obs.muted.get("Mic") == Some(&true)).await;
    r.fake.event(
        "SceneItemEnableStateChanged",
        json!({"sceneName": "Main", "sceneItemId": 7, "sceneItemEnabled": true}),
    );
    r.until(|s| s.obs.visible.get(&("Main".into(), "Cam".into())) == Some(&true))
        .await;
    r.fake
        .event("RecordStateChanged", json!({"outputActive": false}));
    r.until(|s| !s.obs.recording).await;
}

#[tokio::test]
async fn disconnect_marks_unavailable_and_reconnects() {
    let r = Rig::start(None, None, watched(&["Mic"], &[])).await;
    r.fake.with(|s| {
        s.recording = true;
        s.muted.insert("Mic".into(), true);
    });
    // The first connection may predate the fixture; start clean.
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    let snap = r.connected().await;
    assert!(snap.obs.recording);

    r.fake.refuse(true);
    r.fake.kick();
    let down = r.until(|s| !s.obs.connected).await;
    assert!(!down.obs.recording, "stale state must be cleared");
    assert!(down.obs.muted.is_empty());
    r.status_is(|s| matches!(s, ObsStatus::Unreachable(_)))
        .await;
    // The server changes while the client is away.
    r.fake.with(|s| {
        s.recording = false;
        s.scene = "Game".into();
        s.muted.insert("Mic".into(), false);
    });
    r.fake.refuse(false);
    let up = r.until(|s| s.obs.connected).await;
    assert!(!up.obs.recording);
    assert_eq!(up.obs.scene.as_deref(), Some("Game"));
    assert_eq!(up.obs.muted.get("Mic"), Some(&false));
}

#[tokio::test]
async fn command_when_disconnected_is_not_connected_error() {
    let fake = FakeObs::start(None).await;
    let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
        enabled: false,
        host: "127.0.0.1".into(),
        port: fake.addr.port(),
    }));
    let (_tx, rx) = watch::channel(Watched::default());
    let client = ObsClient::spawn_with_timing(
        settings,
        Arc::new(MemorySecretStore::new(None)),
        Arc::new(LiveHub::new()),
        rx,
        fast(),
    );
    assert!(matches!(
        client.command(ObsCommand::ToggleRecord).await,
        Err(ObsError::NotConnected)
    ));
    assert!(matches!(client.lists().await, Err(ObsError::NotConnected)));
    assert_eq!(*client.status().borrow(), ObsStatus::Disabled);
    assert_eq!(fake.connections(), 0, "disabled must not connect");
}

#[tokio::test]
async fn commands_send_expected_requests() {
    let r = Rig::start(None, None, watched(&["Mic"], &[("Main", "Cam")])).await;
    r.fake.with(|s| {
        s.muted.insert("Mic".into(), false);
        s.items.push(item("Main", "Cam", 7, true));
    });
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    r.connected().await;
    r.fake.with(|s| s.requests.clear());

    r.client
        .command(ObsCommand::SetScene("Game".into()))
        .await
        .unwrap();
    r.client.command(ObsCommand::ToggleRecord).await.unwrap();
    r.client.command(ObsCommand::ToggleStream).await.unwrap();
    r.client
        .command(ObsCommand::ToggleMute("Mic".into()))
        .await
        .unwrap();
    r.client
        .command(ObsCommand::ToggleSource {
            scene: "Main".into(),
            source: "Cam".into(),
        })
        .await
        .unwrap();

    let reqs = r.fake.requests();
    let want = vec![
        (
            "SetCurrentProgramScene".to_string(),
            json!({"sceneName": "Game"}),
        ),
        ("ToggleRecord".to_string(), serde_json::Value::Null),
        ("ToggleStream".to_string(), serde_json::Value::Null),
        ("ToggleInputMute".to_string(), json!({"inputName": "Mic"})),
        (
            "GetSceneItemId".to_string(),
            json!({"sceneName": "Main", "sourceName": "Cam"}),
        ),
        (
            "GetSceneItemEnabled".to_string(),
            json!({"sceneName": "Main", "sceneItemId": 7}),
        ),
        (
            "SetSceneItemEnabled".to_string(),
            json!({"sceneName": "Main", "sceneItemId": 7, "sceneItemEnabled": false}),
        ),
    ];
    assert_eq!(reqs, want);

    // A failing request surfaces as an error, not a disconnect.
    let err = r
        .client
        .command(ObsCommand::ToggleMute("Nope".into()))
        .await
        .unwrap_err();
    assert!(
        matches!(err, ObsError::Request { code: 600, .. }),
        "{err:?}"
    );
    assert!(r.hub.snapshot().obs.connected);
}

#[tokio::test]
async fn toggle_source_asks_obs_when_not_watched() {
    let r = Rig::start(None, None, Watched::default()).await;
    r.fake.with(|s| s.items.push(item("Main", "Cam", 7, false)));
    r.connected().await;
    r.fake.with(|s| s.requests.clear());
    r.client
        .command(ObsCommand::ToggleSource {
            scene: "Main".into(),
            source: "Cam".into(),
        })
        .await
        .unwrap();
    let names: Vec<_> = r.fake.requests().into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "GetSceneItemId",
            "GetSceneItemEnabled",
            "SetSceneItemEnabled"
        ]
    );
    assert!(r.fake.state.lock().unwrap().items[0].enabled);
}

#[tokio::test]
async fn lists_returns_scenes_inputs_items() {
    let r = Rig::start(None, None, Watched::default()).await;
    r.fake.with(|s| {
        s.muted.insert("Mic".into(), false);
        s.items.push(item("Main", "Cam", 1, true));
        s.items.push(item("Game", "Cap:ture/é", 2, true));
    });
    r.connected().await;
    let l = r.client.lists().await.unwrap();
    assert_eq!(l.scenes, ["Main", "Game"]);
    assert_eq!(l.inputs, ["Mic"]);
    assert_eq!(
        l.items,
        [
            ("Main".to_string(), "Cam".to_string()),
            ("Game".to_string(), "Cap:ture/é".to_string())
        ]
    );
}

#[tokio::test]
async fn weird_names_round_trip() {
    let name = "Mic: front/rear — ñ 日本 \"q\"";
    let scene = "Scene: A/B ✓";
    let r = Rig::start(None, None, watched(&[name], &[(scene, name)])).await;
    r.fake.with(|s| {
        s.scenes.push(scene.into());
        s.muted.insert(name.into(), true);
        s.items.push(item(scene, name, 3, true));
    });
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    let snap = r.connected().await;
    assert_eq!(snap.obs.muted.get(name), Some(&true));
    assert_eq!(
        snap.obs.visible.get(&(scene.to_string(), name.to_string())),
        Some(&true)
    );
    r.client
        .command(ObsCommand::ToggleMute(name.into()))
        .await
        .unwrap();
    assert_eq!(
        r.fake.requests().last().unwrap().1,
        json!({"inputName": name})
    );
    r.client
        .command(ObsCommand::SetScene(scene.into()))
        .await
        .unwrap();
    assert_eq!(r.fake.state.lock().unwrap().scene, scene);
}

#[tokio::test]
async fn settings_change_reconnects() {
    let r = Rig::start(None, None, Watched::default()).await;
    r.connected().await;
    let other = FakeObs::start(None).await;
    other.with(|s| s.recording = true);
    r.settings
        .save(ObsSettings {
            enabled: true,
            host: "127.0.0.1".into(),
            port: other.addr.port(),
        })
        .unwrap();
    r.until(|s| s.obs.connected && s.obs.recording).await;
    assert_eq!(other.connections(), 1);

    r.settings
        .save(ObsSettings {
            enabled: false,
            host: "127.0.0.1".into(),
            port: other.addr.port(),
        })
        .unwrap();
    r.status_is(|s| *s == ObsStatus::Disabled).await;
    r.until(|s| !s.obs.connected).await;
}

#[tokio::test]
async fn turned_off_it_disconnects_and_leaves_the_settings_alone() {
    let r = Rig::start(None, None, Watched::default()).await;
    r.connected().await;
    r.client.set_on(false);
    r.status_is(|s| *s == ObsStatus::Disabled).await;
    r.until(|s| !s.obs.connected).await;
    assert!(r.settings.get().enabled);

    // Neither new settings nor a new password bring it back.
    r.settings.save(r.settings.get()).unwrap();
    r.client.reconnect();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(r.fake.connections(), 1);

    r.client.set_on(true);
    r.connected().await;
    assert_eq!(r.fake.connections(), 2);
}

#[tokio::test]
async fn unreachable_server_reports_status_and_keeps_trying() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
        enabled: true,
        host: "127.0.0.1".into(),
        port,
    }));
    let (_tx, rx) = watch::channel(Watched::default());
    let client = ObsClient::spawn_with_timing(
        settings,
        Arc::new(MemorySecretStore::new(None)),
        Arc::new(LiveHub::new()),
        rx,
        fast(),
    );
    let mut st = client.status();
    tokio::time::timeout(
        WAIT,
        st.wait_for(|s| matches!(s, ObsStatus::Unreachable(_))),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn test_connection_returns_version_and_maps_errors() {
    let fake = FakeObs::start(Some("pw")).await;
    let s = ObsSettings {
        enabled: false,
        host: "127.0.0.1".into(),
        port: fake.addr.port(),
    };
    assert_eq!(ObsClient::test(&s, Some("pw")).await.unwrap(), "30.2.3");
    assert!(matches!(
        ObsClient::test(&s, Some("bad")).await,
        Err(ObsError::AuthFailed)
    ));
    assert!(matches!(
        ObsClient::test(&s, None).await,
        Err(ObsError::AuthFailed)
    ));
    drop(fake);
}

// ---- password hygiene ----

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Capture {
    type Writer = Capture;
    fn make_writer(&'a self) -> Capture {
        self.clone()
    }
}

fn captured() -> &'static Capture {
    static C: OnceLock<Capture> = OnceLock::new();
    C.get_or_init(|| {
        let c = Capture::default();
        let sub = tracing_subscriber::fmt()
            .with_writer(c.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(sub).expect("only this test binary sets it");
        c
    })
}

#[tokio::test]
async fn password_never_in_logs_or_errors() {
    const PW: &str = "Zx9-hunter2-SECRET-pw";
    let cap = captured();
    let r = Rig::start(Some(PW), Some(PW), watched(&["Mic"], &[])).await;
    r.connected().await;
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    r.connected().await;

    // Wrong password, through the client and through `test`.
    let bad = Rig::start(Some(PW), Some("not-the-password-xyz"), Watched::default()).await;
    bad.status_is(|s| *s == ObsStatus::AuthFailed).await;
    let s = ObsSettings {
        enabled: true,
        host: "127.0.0.1".into(),
        port: r.fake.addr.port(),
    };
    let err = ObsClient::test(&s, Some("also-wrong")).await.unwrap_err();
    let err_ok_pw = ObsClient::test(&s, Some(PW)).await;
    assert!(err_ok_pw.is_ok());

    // Debug of everything that could carry it.
    let rendered = [
        format!("{s:?}"),
        format!("{:?}", r.settings.get()),
        format!("{err:?}"),
        format!("{err}"),
        format!("{:?}", ObsError::AuthFailed),
        format!("{:?}", ObsStatus::AuthFailed),
        format!("{:?}", r.client.status().borrow().clone()),
        format!("{:?}", bad.client.status().borrow().clone()),
        format!("{:?}", r.secrets),
    ];
    for text in &rendered {
        assert!(!text.contains(PW), "leaked: {text}");
        assert!(!text.contains("not-the-password-xyz"), "leaked: {text}");
    }
    // The wrong password string must not appear in logs either.
    let logs = String::from_utf8_lossy(&cap.0.lock().unwrap()).to_string();
    assert!(
        logs.contains("obs"),
        "the capture subscriber saw nothing:\n{logs}"
    );
    assert!(!logs.contains(PW), "password in logs");
    assert!(
        !logs.contains("not-the-password-xyz"),
        "bad password in logs"
    );
    assert!(!logs.contains("also-wrong"), "password in logs");
}

// ---- watched_from ----

fn button(id: &str, slot: u16, action: ActionDef, state: Option<StateDef>) -> ButtonDef {
    ButtonDef {
        id: id.into(),
        slot,
        label: id.into(),
        face: Face::None,
        bg: "#000000".into(),
        fg: "#ffffff".into(),
        mode: ButtonMode::Tap,
        action,
        state,
    }
}

#[test]
fn watched_from_collects_actions_and_explicit_sources() {
    let obs = |op, scene: Option<&str>, source: Option<&str>| ActionDef::Obs {
        op,
        scene: scene.map(str::to_string),
        source: source.map(str::to_string),
    };
    let explicit = StateDef {
        source: Some("obs.sourceMuted:Aux: 1".into()),
        on_face: None,
        on_bg: None,
        on_label: None,
    };
    let deck = DeckConfig {
        version: 1,
        home: "home".into(),
        pages: vec![
            PageConfig {
                id: "home".into(),
                name: "Home".into(),
                parent: None,
                rows: 2,
                cols: 2,
                buttons: vec![
                    button("a", 0, obs(ObsOp::ToggleMute, None, Some("Mic")), None),
                    button(
                        "b",
                        1,
                        obs(ObsOp::ToggleSource, Some("Main"), Some("Cam")),
                        None,
                    ),
                    button("c", 2, obs(ObsOp::ToggleRecord, None, None), None),
                    button(
                        "d",
                        3,
                        ActionDef::Hotkey {
                            chord: "ctrl+a".into(),
                        },
                        Some(explicit),
                    ),
                ],
            },
            PageConfig {
                id: "p2".into(),
                name: "P2".into(),
                parent: Some("home".into()),
                rows: 1,
                cols: 1,
                buttons: vec![button(
                    "e",
                    0,
                    obs(ObsOp::ToggleMute, None, Some("Mic")),
                    None,
                )],
            },
        ],
    };
    let w = watched_from(&deck);
    assert_eq!(
        w.muted,
        BTreeSet::from(["Mic".to_string(), "Aux: 1".to_string()])
    );
    assert_eq!(
        w.visible,
        BTreeSet::from([("Main".to_string(), "Cam".to_string())])
    );
}

// ---- stores ----

#[test]
fn settings_store_round_trip_and_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("obs.json");
    let store = ObsSettingsStore::load_or_create(path.clone()).unwrap();
    assert_eq!(store.get(), ObsSettings::default());
    assert_eq!(ObsSettings::default().port, 4455);
    let mut rx = store.subscribe();
    let s = ObsSettings {
        enabled: true,
        host: "10.0.0.2".into(),
        port: 4466,
    };
    store.save(s.clone()).unwrap();
    assert!(rx.try_recv().is_ok());
    assert_eq!(
        ObsSettingsStore::load_or_create(path.clone())
            .unwrap()
            .get(),
        s
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"enabled\""), "{text}");

    std::fs::write(&path, b"{ not json").unwrap();
    assert!(ObsSettingsStore::load_or_create(path.clone()).is_err());
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"{ not json",
        "corrupt file untouched"
    );
}

#[test]
fn file_secret_store_is_private_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("obs.secret");
    let store = FileSecretStore::new(path.clone());
    assert!(store.is_fallback());
    assert_eq!(store.get().unwrap(), None);
    store.set(Some("pä:ss w/ord")).unwrap();
    assert_eq!(store.get().unwrap().as_deref(), Some("pä:ss w/ord"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    store.set(Some("second")).unwrap();
    assert_eq!(store.get().unwrap().as_deref(), Some("second"));
    store.set(None).unwrap();
    assert_eq!(store.get().unwrap(), None);
    store.set(None).unwrap();
}

// ---- fix round 1 ----

fn key(scene: &str, source: &str) -> (String, String) {
    (scene.to_string(), source.to_string())
}

#[tokio::test]
async fn scene_item_removed_and_recreated() {
    let r = Rig::start(None, None, watched(&[], &[("Main", "Cam")])).await;
    r.fake.with(|s| s.items.push(item("Main", "Cam", 7, true)));
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    r.until(|s| s.obs.visible.get(&key("Main", "Cam")) == Some(&true))
        .await;

    r.fake.with(|s| s.items.clear());
    r.fake.event(
        "SceneItemRemoved",
        json!({"sceneName": "Main", "sourceName": "Cam", "sceneItemId": 7}),
    );
    r.until(|s| s.obs.connected && !s.obs.visible.contains_key(&key("Main", "Cam")))
        .await;

    // Re-added with a new id: the new id must be learned.
    r.fake.with(|s| s.items.push(item("Main", "Cam", 9, true)));
    r.fake.event(
        "SceneItemCreated",
        json!({"sceneName": "Main", "sourceName": "Cam", "sceneItemId": 9}),
    );
    r.until(|s| s.obs.visible.get(&key("Main", "Cam")) == Some(&true))
        .await;
    r.fake.event(
        "SceneItemEnableStateChanged",
        json!({"sceneName": "Main", "sceneItemId": 9, "sceneItemEnabled": false}),
    );
    r.until(|s| s.obs.visible.get(&key("Main", "Cam")) == Some(&false))
        .await;
}

#[tokio::test]
async fn scene_rename_and_removal_turn_buttons_off() {
    let r = Rig::start(
        None,
        None,
        watched(&[], &[("Main", "Cam"), ("Game", "Cam")]),
    )
    .await;
    r.fake.with(|s| {
        s.items.push(item("Main", "Cam", 7, true));
        s.items.push(item("Game", "Cam", 8, true));
    });
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    r.until(|s| s.obs.visible.len() == 2).await;

    r.fake.with(|s| {
        for i in s.items.iter_mut().filter(|i| i.scene == "Main") {
            i.scene = "Main2".into();
        }
        s.scene = "Main2".into();
    });
    r.fake.event(
        "SceneNameChanged",
        json!({"oldSceneName": "Main", "sceneName": "Main2"}),
    );
    r.until(|s| !s.obs.visible.contains_key(&key("Main", "Cam")))
        .await;
    assert_eq!(
        r.hub.snapshot().obs.visible.get(&key("Game", "Cam")),
        Some(&true)
    );

    r.fake.with(|s| s.items.retain(|i| i.scene != "Game"));
    r.fake.event("SceneRemoved", json!({"sceneName": "Game"}));
    r.until(|s| s.obs.visible.is_empty()).await;
}

#[tokio::test]
async fn input_removed_and_renamed_drop_state() {
    let r = Rig::start(None, None, watched(&["Mic", "Aux"], &[("Main", "Mic")])).await;
    r.fake.with(|s| {
        s.muted.insert("Mic".into(), true);
        s.muted.insert("Aux".into(), false);
        s.items.push(item("Main", "Mic", 3, true));
    });
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    r.until(|s| s.obs.muted.len() == 2 && s.obs.visible.len() == 1)
        .await;

    r.fake.with(|s| {
        s.muted.remove("Aux");
    });
    r.fake.event("InputRemoved", json!({"inputName": "Aux"}));
    r.until(|s| !s.obs.muted.contains_key("Aux")).await;
    assert_eq!(r.hub.snapshot().obs.muted.get("Mic"), Some(&true));

    r.fake.with(|s| {
        let m = s.muted.remove("Mic").unwrap();
        s.muted.insert("Mic2".into(), m);
        s.items.clear();
    });
    r.fake.event(
        "InputNameChanged",
        json!({"oldInputName": "Mic", "inputName": "Mic2"}),
    );
    r.until(|s| !s.obs.muted.contains_key("Mic") && s.obs.visible.is_empty())
        .await;
}

#[tokio::test]
async fn scene_read_from_scene_name_only_answer() {
    let fake = FakeObs::start(None).await;
    fake.with(|s| {
        s.scene = "Solo".into();
        s.scene_name_only = true;
    });
    let r = {
        let hub = Arc::new(LiveHub::new());
        let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
            enabled: true,
            host: "127.0.0.1".into(),
            port: fake.addr.port(),
        }));
        let (tx, rx) = watch::channel(Watched::default());
        let c = ObsClient::spawn_with_timing(
            settings,
            Arc::new(MemorySecretStore::new(None)),
            hub.clone(),
            rx,
            fast(),
        );
        (hub, tx, c)
    };
    let mut sub = r.0.subscribe();
    let snap = tokio::time::timeout(WAIT, sub.wait_for(|s| s.obs.connected))
        .await
        .unwrap()
        .unwrap()
        .clone();
    assert_eq!(snap.obs.scene.as_deref(), Some("Solo"));
}

#[tokio::test]
async fn toggle_source_always_reads_fresh_and_does_not_track_unwatched() {
    let r = Rig::start(None, None, Watched::default()).await;
    r.fake.with(|s| s.items.push(item("Main", "Cam", 7, true)));
    r.connected().await;
    r.fake.with(|s| s.requests.clear());
    let cmd = || ObsCommand::ToggleSource {
        scene: "Main".into(),
        source: "Cam".into(),
    };
    r.client.command(cmd()).await.unwrap();
    // Changed behind our back (no event): the next toggle must still be right.
    r.fake.with(|s| s.items[0].enabled = true);
    r.client.command(cmd()).await.unwrap();
    let names: Vec<_> = r.fake.requests().into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "GetSceneItemId",
            "GetSceneItemEnabled",
            "SetSceneItemEnabled"
        ]
        .repeat(2)
    );
    assert!(!r.fake.state.lock().unwrap().items[0].enabled);
    assert!(r.hub.snapshot().obs.visible.is_empty());
    // An event for the unwatched item is ignored.
    r.fake.event(
        "SceneItemEnableStateChanged",
        json!({"sceneName": "Main", "sceneItemId": 7, "sceneItemEnabled": true}),
    );
    r.client.command(ObsCommand::ToggleRecord).await.unwrap();
    assert!(r.hub.snapshot().obs.visible.is_empty());
}

fn slow_fail() -> ObsTiming {
    ObsTiming {
        backoff_base: Duration::from_millis(40),
        backoff_max: Duration::from_millis(160),
        request_timeout: Duration::from_millis(300),
    }
}

#[tokio::test]
async fn request_timeout_fails_only_that_call() {
    let r = Rig::start_with(None, None, Watched::default(), slow_fail()).await;
    r.connected().await;
    r.fake.with(|s| s.hang.push("ToggleRecord".into()));
    let err = r
        .client
        .command(ObsCommand::ToggleRecord)
        .await
        .unwrap_err();
    assert_eq!(err, ObsError::Timeout);
    // Same connection, still usable.
    assert_eq!(r.fake.connections(), 1);
    assert!(r.hub.snapshot().obs.connected);
    r.client.command(ObsCommand::ToggleStream).await.unwrap();
    assert_eq!(r.fake.connections(), 1);
}

#[tokio::test]
async fn repeated_timeouts_drop_the_connection() {
    let r = Rig::start_with(None, None, Watched::default(), slow_fail()).await;
    r.connected().await;
    r.fake.with(|s| s.hang.push("ToggleRecord".into()));
    for _ in 0..3 {
        let _ = r.client.command(ObsCommand::ToggleRecord).await;
    }
    r.until(|s| !s.obs.connected).await;
}

#[tokio::test]
async fn command_in_flight_when_connection_drops_errors_promptly() {
    let timing = ObsTiming {
        request_timeout: Duration::from_secs(10),
        ..fast()
    };
    let r = Rig::start_with(None, None, Watched::default(), timing).await;
    r.connected().await;
    r.fake.with(|s| s.hang.push("ToggleRecord".into()));
    let client = r.client.clone();
    let call = tokio::spawn(async move { client.command(ObsCommand::ToggleRecord).await });
    // Wait until the request is on the wire.
    let started = std::time::Instant::now();
    while !r.fake.requests().iter().any(|(n, _)| n == "ToggleRecord") {
        assert!(started.elapsed() < WAIT);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    r.fake.refuse(true);
    r.fake.kick();
    let res = tokio::time::timeout(Duration::from_secs(2), call)
        .await
        .expect("caller must not wait for the request timeout")
        .unwrap();
    assert!(res.is_err(), "{res:?}");
    r.until(|s| !s.obs.connected).await;
}

#[tokio::test]
async fn settings_change_resets_backoff() {
    let timing = ObsTiming {
        backoff_base: Duration::from_millis(200),
        backoff_max: Duration::from_secs(10),
        request_timeout: Duration::from_millis(500),
    };
    let r = Rig::start_with(None, None, Watched::default(), timing).await;
    r.connected().await;
    r.fake.refuse(true);
    r.fake.kick();
    r.until(|s| !s.obs.connected).await;
    // Fail long enough that the next retry is >1 s away (200, 400, 800, 1600).
    tokio::time::sleep(Duration::from_millis(1700)).await;
    r.fake.refuse(false);
    let t = std::time::Instant::now();
    r.settings.save(r.settings.get()).unwrap();
    r.connected().await;
    assert!(
        t.elapsed() < Duration::from_millis(400),
        "{:?}",
        t.elapsed()
    );
}

#[test]
fn file_secret_store_trims_one_trailing_newline_and_uses_unique_tmp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("obs.secret");
    let store = FileSecretStore::new(path.clone());
    for (raw, want) in [
        ("abc\n", "abc"),
        ("abc\r\n", "abc"),
        ("abc\n\n", "abc\n"),
        ("abc", "abc"),
    ] {
        std::fs::write(&path, raw).unwrap();
        assert_eq!(store.get().unwrap().as_deref(), Some(want), "{raw:?}");
    }
    store.set(Some("x")).unwrap();
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["obs.secret"], "no tmp file left behind");
}
