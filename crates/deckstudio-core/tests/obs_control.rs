//! `ObsClientControl` (the dispatcher's blocking view of the client) and the deck →
//! watched-set sync, against the scripted obs-websocket server.

#[path = "support/fake_obs.rs"]
mod fake_obs;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use deckstudio_core::deck::{
    ActionDef, ButtonDef, DeckConfig, Face, ObsOp, PageConfig, TargetOs, default_deck,
};
use deckstudio_core::deck_store::DeckStore;
use deckstudio_core::dispatcher::{ObsClientControl, ObsControl};
use deckstudio_core::live::LiveHub;
use deckstudio_core::obs::{ObsClient, ObsCommand, ObsStatus, ObsTiming, Watched, watched_from};
use deckstudio_core::obs_settings::{ObsSettings, ObsSettingsStore, SecretStore};
use deckstudio_core::protocol::ButtonMode;
use fake_obs::FakeObs;
use tokio::sync::watch;

const WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct NoSecret(Mutex<Option<String>>);

impl SecretStore for NoSecret {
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

fn spawn_client(
    fake: &FakeObs,
    hub: Arc<LiveHub>,
    watched: watch::Receiver<Watched>,
) -> Arc<ObsClient> {
    let settings = Arc::new(ObsSettingsStore::in_memory(ObsSettings {
        enabled: true,
        host: "127.0.0.1".into(),
        port: fake.addr.port(),
    }));
    ObsClient::spawn_with_timing(
        settings,
        Arc::new(NoSecret::default()),
        hub,
        watched,
        ObsTiming {
            backoff_base: Duration::from_millis(40),
            backoff_max: Duration::from_millis(160),
            request_timeout: Duration::from_millis(1500),
        },
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn obs_client_control_runs_commands_from_a_blocking_thread() {
    let fake = FakeObs::start(None).await;
    fake.with(|s| {
        s.scenes = vec!["Main".into(), "Game".into()];
        s.scene = "Main".into();
    });
    let (_tx, rx) = watch::channel(Watched::default());
    let client = spawn_client(&fake, Arc::new(LiveHub::new()), rx);
    let mut status = client.status();
    tokio::time::timeout(WAIT, status.wait_for(|s| *s == ObsStatus::Connected))
        .await
        .unwrap()
        .unwrap();

    let control = Arc::new(ObsClientControl::new(
        client.clone(),
        tokio::runtime::Handle::current(),
    ));
    let c = control.clone();
    tokio::task::spawn_blocking(move || c.command(ObsCommand::SetScene("Game".into())))
        .await
        .unwrap()
        .unwrap();
    assert!(
        fake.requests()
            .iter()
            .any(|(n, d)| n == "SetCurrentProgramScene" && d["sceneName"] == "Game")
    );
    // OBS gone: the blocking call fails fast with a plain message, no panic.
    fake.kick();
    fake.refuse(true);
    tokio::time::timeout(WAIT, status.wait_for(|s| *s != ObsStatus::Connected))
        .await
        .unwrap()
        .unwrap();
    let err = tokio::task::spawn_blocking(move || control.command(ObsCommand::ToggleRecord))
        .await
        .unwrap()
        .unwrap_err();
    assert!(!err.is_empty());
}

fn obs_button(
    id: &str,
    slot: u16,
    op: ObsOp,
    scene: Option<&str>,
    source: Option<&str>,
) -> ButtonDef {
    ButtonDef {
        id: id.into(),
        slot,
        label: id.into(),
        face: Face::None,
        bg: "#000000".into(),
        fg: "#FFFFFF".into(),
        mode: ButtonMode::Tap,
        action: ActionDef::Obs {
            op,
            scene: scene.map(Into::into),
            source: source.map(Into::into),
        },
        state: None,
    }
}

fn deck_with(buttons: Vec<ButtonDef>) -> DeckConfig {
    DeckConfig {
        version: 1,
        home: "main".into(),
        pages: vec![PageConfig {
            id: "main".into(),
            name: "main".into(),
            parent: None,
            rows: 3,
            cols: 3,
            buttons,
        }],
    }
}

#[tokio::test]
async fn watched_set_follows_deck_changes() {
    let deck = Arc::new(DeckStore::in_memory(default_deck(TargetOs::Windows)));
    let (tx, mut rx) = watch::channel(watched_from(&deck.get()));
    assert_eq!(*rx.borrow(), Watched::default());
    let task = deckstudio_core::obs::keep_watched_in_sync(deck.clone(), tx);

    deck.save(deck_with(vec![
        obs_button("mic", 1, ObsOp::ToggleMute, None, Some("Mic")),
        obs_button("cam", 2, ObsOp::ToggleSource, Some("Main"), Some("Cam")),
    ]))
    .unwrap();
    tokio::time::timeout(WAIT, rx.changed())
        .await
        .unwrap()
        .unwrap();
    let w = rx.borrow_and_update().clone();
    assert!(w.muted.contains("Mic"));
    assert!(w.visible.contains(&("Main".to_string(), "Cam".to_string())));

    // A save that does not change what is watched does not wake the client.
    deck.save(deck_with(vec![
        obs_button("mic", 1, ObsOp::ToggleMute, None, Some("Mic")),
        obs_button("cam", 2, ObsOp::ToggleSource, Some("Main"), Some("Cam")),
        obs_button("rec", 3, ObsOp::ToggleRecord, None, None),
    ]))
    .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(200), rx.changed())
            .await
            .is_err()
    );

    deck.save(deck_with(vec![])).unwrap();
    tokio::time::timeout(WAIT, rx.changed())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(*rx.borrow(), Watched::default());
    task.abort();
}

#[tokio::test]
async fn watched_initial_value_is_sent_after_subscribing() {
    let deck = Arc::new(DeckStore::in_memory(deck_with(vec![obs_button(
        "mic",
        1,
        ObsOp::ToggleMute,
        None,
        Some("Mic"),
    )])));
    // The channel starts from a stale value: the helper corrects it right away.
    let (tx, rx) = watch::channel(Watched::default());
    let task = deckstudio_core::obs::keep_watched_in_sync(deck, tx);
    assert!(rx.borrow().muted.contains("Mic"));
    task.abort();
}
