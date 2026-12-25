//! Plugins as phones see them: `plugins` and `pluginMessage` on `/ws`, `/plugin/<id>`, and what is
//! left out while a built-in one is off. The `fake_plugin` example plays the webcam.

mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use deckstudio_core::dashboard::DashboardStore;
use deckstudio_core::deck::{ActionDef, Metric, ObsOp};
use deckstudio_core::devices::DeviceStore;
use deckstudio_core::icon_store::IconStore;
use deckstudio_core::input::RecordingBackend;
use deckstudio_core::launcher::RecordingLauncher;
use deckstudio_core::pairing::PairingManager;
use deckstudio_core::panel::{PanelConfig, default_panel};
use deckstudio_core::panel_store::PanelStore;
use deckstudio_core::plugins::process::{Status, Timing};
use deckstudio_core::plugins::{Config, Fetch, Plugins, Release};
use deckstudio_core::protocol::{ButtonMode, ClientMessage, ErrorCode, ServerMessage};
use deckstudio_core::server::{AgentState, bind, serve};
use deckstudio_core::speaker::SpeakerHub;
use deckstudio_core::speaker_store::SpeakerStore;
use deckstudio_sound::SoundPlayer;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use support::client::{Phone, Session, connect, pair_message, recv_plain, send_plain};
use support::plugin::{release, wait_for};
use support::rig::{Rig, button, hotkey, single_page_deck};
use support::sound::FakeSource;

const DATA: u8 = 1;

struct Nowhere;
impl Fetch for Nowhere {
    fn fetch(&self, _: &str) -> Result<Vec<u8>, String> {
        Err("no network here".to_owned())
    }
}

struct Harness {
    addr: SocketAddr,
    state: AgentState,
    plugins: Arc<Plugins>,
    _rig: Rig,
    _dirs: [tempfile::TempDir; 3],
}

async fn start() -> Harness {
    start_with(default_panel(), Duration::from_secs(10)).await
}

async fn start_with(panel: PanelConfig, idle: Duration) -> Harness {
    let dirs = [(); 3].map(|()| tempfile::tempdir().unwrap());
    let release_info = Release::new("1.2.3", "x86_64-pc-windows-msvc", "");
    let file = dirs[1].path().join(release_info.file_name("webcam"));
    std::fs::write(file, release("1.2.3", false, &[])).unwrap();
    let plugins = Plugins::new(Config {
        dir: dirs[0].path().to_owned(),
        release: release_info,
        local: Some(dirs[1].path().to_owned()),
        fetch: Arc::new(Nowhere),
        windows_build: None,
        timing: Timing::default(),
    });

    let backend = Arc::new(RecordingBackend::default());
    let obs = ActionDef::Obs {
        op: ObsOp::ToggleRecord,
        scene: None,
        source: None,
    };
    let cpu = ActionDef::Monitor {
        metric: Metric::Cpu,
    };
    let deck = single_page_deck(
        3,
        vec![
            button("copy", 0, ButtonMode::Tap, hotkey("ctrl+c")),
            button("record", 1, ButtonMode::Tap, obs),
            button("cpu", 2, ButtonMode::Tap, cpu),
        ],
    );
    let launcher = Arc::new(RecordingLauncher::default());
    let rig = Rig::build(Some(backend.clone()), launcher, |_| deck);
    let dashboard = DashboardStore::in_memory();
    dashboard.add_todo("Milk", "", None, None).unwrap();
    let state = AgentState::new(
        rig.deck.clone(),
        Arc::new(IconStore::open(dirs[2].path().join("icons")).unwrap()),
        backend,
        rig.launcher.clone(),
        Arc::new(SoundPlayer::new(rig.out.clone())),
        rig.sound_store.clone(),
        rig.hub.clone(),
        rig.obs.clone(),
        rig.audio.clone(),
        Arc::new(DeviceStore::in_memory()),
        Arc::new(PairingManager::new()),
        Arc::new(dashboard),
        Arc::new(PanelStore::in_memory(panel)),
        "TEST-PC".into(),
        "1.2.3".into(),
    )
    .with_hello_timeout(Duration::from_millis(300))
    .with_idle_timeout(idle)
    .with_speaker(SpeakerHub::new(
        FakeSource::new(),
        SpeakerStore::in_memory(),
    ))
    .with_plugins(plugins.clone());
    let listener = bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, state.clone()));
    Harness {
        addr,
        state,
        plugins,
        _rig: rig,
        _dirs: dirs,
    }
}

impl Harness {
    fn url(&self, path: &str) -> String {
        format!("ws://{}{path}", self.addr)
    }

    async fn pair(&self, device_id: &str) -> Phone {
        let secret = self.state.pairing().start(Instant::now());
        let mut phone = Phone::new(device_id);
        let mut ws = connect(&self.url("/ws")).await;
        phone.pair(&mut ws, &secret).await;
        phone
    }

    /// Installs the fake webcam and waits until it runs.
    async fn webcam(&self) {
        let plugins = self.plugins.clone();
        tokio::task::spawn_blocking(move || {
            plugins.install("webcam").unwrap();
            wait_for("the webcam", || plugins.is_on("webcam"));
        })
        .await
        .unwrap();
    }

    async fn switch(&self, id: &'static str, on: bool) {
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || state.enable_plugin(id, on).unwrap())
            .await
            .unwrap();
    }

    /// The phone on `/ws`, past everything a fresh session gets.
    async fn login(&self, phone: &Phone) -> (Session, Login) {
        let mut s = phone.authenticate(connect(&self.url("/ws")).await).await;
        assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
        let mut login = Login::default();
        while login.alerts.is_none() {
            login.take(s.recv().await);
        }
        (s, login)
    }

    /// The phone on `/plugin/<id>`, before `welcome`.
    async fn plugin(&self, phone: &Phone, id: &str) -> Session {
        let url = self.url(&format!("/plugin/{id}"));
        phone.authenticate(connect(&url).await).await
    }

    async fn on_webcam(&self, phone: &Phone) -> Session {
        let mut s = self.plugin(phone, "webcam").await;
        assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
        s
    }

    fn webcam_state(&self) -> Value {
        let list = self.plugins.list();
        list[0].state.clone().unwrap_or_default()
    }

    async fn wait_state(&self, state: Value) {
        for _ in 0..500 {
            if self.webcam_state() == state {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("expected {state}, got {}", self.webcam_state());
    }
}

/// The last message of each kind.
#[derive(Default, Debug)]
struct Login {
    plugins: Option<Vec<String>>,
    buttons: Vec<String>,
    widgets: Vec<String>,
    pages: Vec<String>,
    todos: usize,
    alerts: Option<bool>,
}

impl Login {
    fn take(&mut self, message: ServerMessage) {
        match message {
            ServerMessage::Plugins { ids } => self.plugins = Some(ids),
            ServerMessage::Layout(l) => {
                self.buttons = l.buttons.into_iter().map(|b| b.id).collect();
            }
            ServerMessage::Panel(p) => {
                let types = p.pages.iter().flat_map(|p| &p.widgets);
                self.widgets = types.map(|w| w.kind.type_name().to_owned()).collect();
                self.pages = p.pages.into_iter().map(|p| p.id).collect();
            }
            ServerMessage::Agenda { todos } => self.todos = todos.len(),
            ServerMessage::Alerts(a) => self.alerts = Some(a.todo_reminders),
            _ => {}
        }
    }
}

async fn send_data(s: &mut Session, bytes: &[u8]) {
    let frame = s.c2s.seal(&[&[DATA], bytes].concat()).unwrap();
    s.send_raw_binary(frame).await;
}

async fn recv_data(s: &mut Session) -> Vec<u8> {
    let frame = tokio::time::timeout(Duration::from_secs(3), s.ws.next()).await;
    let Message::Binary(frame) = frame.unwrap().unwrap().unwrap() else {
        panic!("not a binary frame");
    };
    let plain = s.s2c.open(&frame).unwrap();
    assert_eq!(plain[0], DATA);
    plain[1..].to_vec()
}

#[tokio::test]
async fn phones_know_what_runs() {
    let h = start().await;
    let phone = h.pair("d1").await;
    let mut s = phone.authenticate(connect(&h.url("/ws")).await).await;
    assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
    let built_in = [
        "phone-audio",
        "obs",
        "hardware",
        "media",
        "weather",
        "planner",
    ];
    let ids = |ids: &[&str]| ServerMessage::Plugins {
        ids: ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    assert_eq!(s.recv().await, ids(&built_in), "right after welcome");

    let (mut s, _) = h.login(&phone).await;
    h.webcam().await;
    let mut all = vec!["webcam"];
    all.extend(built_in);
    assert_eq!(s.recv().await, ids(&all));
    h.switch("webcam", false).await;
    assert_eq!(s.recv().await, ids(&built_in));
}

#[tokio::test]
async fn data_goes_both_ways_unread() {
    let h = start().await;
    h.webcam().await;
    let phone = h.pair("d1").await;
    let mut s = h.on_webcam(&phone).await;
    h.wait_state(json!({"phones": [{"stream": 1, "id": "d1", "name": "Test Phone"}]}))
        .await;
    send_data(&mut s, b"{not json}").await;
    assert_eq!(recv_data(&mut s).await, b"!{not json}");
    s.send(&ClientMessage::Ping { t: 7 }).await;
    assert_eq!(s.recv().await, ServerMessage::Pong { t: 7 });
    let picture = vec![9; 1024 * 1024];
    send_data(&mut s, &picture).await;
    assert_eq!(recv_data(&mut s).await.len(), picture.len() + 1);

    s.send(&ClientMessage::MediaCmd {
        cmd: deckstudio_core::protocol::MediaCmd::Next,
    })
    .await;
    let code = |m| match m {
        ServerMessage::Error { code, .. } => code,
        other => panic!("expected an error, got {other:?}"),
    };
    assert_eq!(code(s.recv().await), ErrorCode::BadMessage);

    drop(s);
    h.wait_state(json!({"phones": []})).await;
}

#[tokio::test]
async fn a_silent_phone_is_dropped() {
    let h = start_with(default_panel(), Duration::from_millis(500)).await;
    h.webcam().await;
    let mut s = h.on_webcam(&h.pair("d1").await).await;
    s.expect_closed().await;
    h.wait_state(json!({"phones": []})).await;
}

#[tokio::test]
async fn the_plugin_can_end_it() {
    let h = start().await;
    h.webcam().await;
    let mut s = h.on_webcam(&h.pair("d1").await).await;
    let close = h.plugins.call("webcam", "close", json!({"stream": 1}));
    close.await.unwrap();
    s.expect_closed().await;
}

#[tokio::test]
async fn it_ends_with_the_plugin_and_with_the_pairing() {
    let h = start().await;
    h.webcam().await;
    let (one, two) = (h.pair("d1").await, h.pair("d2").await);
    let mut s1 = h.on_webcam(&one).await;
    let mut s2 = h.on_webcam(&two).await;
    h.state.revoke_device("d1").unwrap();
    s1.expect_closed().await;
    send_data(&mut s2, b"a").await;
    assert_eq!(recv_data(&mut s2).await, b"!a");
    h.switch("webcam", false).await;
    s2.expect_closed().await;
}

#[tokio::test]
async fn a_plugin_that_does_not_run_is_unavailable() {
    let h = start().await;
    let phone = h.pair("d1").await;
    for id in ["webcam", "obs", "nothing"] {
        let mut s = h.plugin(&phone, id).await;
        assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
        let ServerMessage::Error { code, .. } = s.recv().await else {
            panic!("{id}: expected an error");
        };
        assert_eq!(code, ErrorCode::Unavailable);
        s.expect_closed().await;
    }
}

#[tokio::test]
async fn nobody_pairs_there() {
    let h = start().await;
    h.webcam().await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url("/plugin/webcam")).await;
    send_plain(&mut ws, &pair_message(&secret, "d9", "Moto")).await;
    let ServerMessage::Error { code, .. } = recv_plain(&mut ws).await else {
        panic!("expected an error");
    };
    assert_eq!(code, ErrorCode::HelloRequired);
    assert!(h.state.devices().get("d9").is_none());
}

#[tokio::test]
async fn a_plugin_can_tell_one_phone_something() {
    let h = start().await;
    h.webcam().await;
    let (one, two) = (h.pair("d1").await, h.pair("d2").await);
    let (mut s1, _) = h.login(&one).await;
    let (mut s2, _) = h.login(&two).await;
    for (id, n) in [("d1", 1), ("nobody", 2), ("d1", 3)] {
        let params = json!({"deviceId": id, "data": {"n": n}});
        h.plugins.call("webcam", "tell", params).await.unwrap();
    }
    for n in [1, 3] {
        let plugin = "webcam".to_owned();
        let data = json!({ "n": n });
        assert_eq!(
            s1.recv().await,
            ServerMessage::PluginMessage { plugin, data }
        );
    }
    s2.expect_silence(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn what_belongs_to_a_plugin_that_is_off_is_left_out() {
    let h = start().await;
    let phone = h.pair("d1").await;
    let (deck, panel) = (h.state.deck().get(), h.state.panel().get());
    let (mut s, before) = h.login(&phone).await;
    assert_eq!(before.buttons, ["copy", "record", "cpu"]);
    assert_eq!((before.todos, before.alerts), (1, Some(true)));
    for kind in ["weather", "todo", "metric", "media"] {
        let there = before.widgets.iter().any(|w| w == kind);
        assert!(there, "the default pages have {kind}: {before:?}");
    }

    let off = ["obs", "hardware", "media", "weather", "planner"];
    for id in off {
        h.switch(id, false).await;
    }
    let mut now = Login::default();
    while now.plugins.as_deref() != Some(&["phone-audio".to_owned()]) || now.alerts.is_none() {
        now.take(s.recv().await);
    }
    while let Some(m) = s.try_recv(Duration::from_millis(100)).await {
        now.take(m);
    }
    assert_eq!(now.buttons, ["copy"]);
    assert_eq!((now.todos, now.alerts), (0, Some(false)));
    let gone = [
        "weather",
        "todo",
        "metric",
        "chart",
        "memory",
        "processes",
        "media",
    ];
    let left = now.widgets.iter().filter(|w| gone.contains(&w.as_str()));
    assert_eq!(left.count(), 0, "{now:?}");
    assert!(now.widgets.iter().any(|w| w == "clock"));

    // A phone that still shows the button gets nowhere with it.
    let press = |id: &str| ClientMessage::Press {
        button_id: id.to_owned(),
        page_id: None,
    };
    s.send(&press("record")).await;
    assert!(matches!(
        s.recv().await,
        ServerMessage::Error {
            code: ErrorCode::UnknownButton,
            ..
        }
    ));
    let todo = h.state.dashboard().todos()[0].id.clone();
    s.send(&ClientMessage::TodoSet {
        id: todo,
        done: true,
    })
    .await;
    assert!(matches!(s.recv().await, ServerMessage::Error { .. }));
    assert!(!h.state.dashboard().todos()[0].done);

    let (_, fresh) = h.login(&phone).await;
    assert_eq!(fresh.buttons, now.buttons);
    assert_eq!(fresh.widgets, now.widgets);
    assert_eq!((fresh.todos, fresh.alerts), (0, Some(false)));
    assert_eq!(h.state.deck().get(), deck, "the user's deck is untouched");
    assert_eq!(h.state.panel().get(), panel, "and so are the pages");

    for id in off {
        h.switch(id, true).await;
    }
    let (_, after) = h.login(&phone).await;
    assert_eq!(after.buttons, before.buttons);
    assert_eq!(after.widgets, before.widgets);
    assert_eq!((after.todos, after.alerts), (1, Some(true)));
}

#[tokio::test]
async fn a_page_with_nothing_left_is_not_shown_unless_it_is_the_only_one() {
    let mut panel = default_panel();
    let widget = |kind: Value| {
        let mut w = json!({"id": "w", "x": 0, "y": 0, "w": 6, "h": 3});
        w["type"] = kind["type"].clone();
        w["options"] = kind["options"].clone();
        serde_json::from_value(w).unwrap()
    };
    panel.pages.truncate(3);
    let todo = json!({"type": "todo", "options": {}});
    let media = json!({"type": "media", "options": {}});
    let ids: Vec<String> = panel.pages.iter().map(|p| p.id.clone()).collect();
    panel.pages[0].widgets = vec![widget(todo)];
    panel.pages[1].widgets = vec![widget(media)];
    panel.pages[2].widgets = vec![]; // the user wants it that way
    let h = start_with(panel, Duration::from_secs(10)).await;
    let phone = h.pair("d1").await;
    h.switch("planner", false).await;
    assert_eq!(h.login(&phone).await.1.pages, ids[1..]);
    h.switch("media", false).await;
    assert_eq!(h.login(&phone).await.1.pages, ids[2..]);

    let mut only = h.state.panel().get();
    only.pages.truncate(1);
    h.state.panel().save(only).unwrap();
    assert_eq!(h.login(&phone).await.1.pages, ids[..1]);
}

#[tokio::test]
async fn phone_audio_can_be_off() {
    let h = start().await;
    let phone = h.pair("d1").await;
    let hub = h.state.speaker().unwrap().clone();
    hub.set_browser_enabled(true).unwrap();
    let open = async || {
        let mut s = phone.authenticate(connect(&h.url("/audio")).await).await;
        assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
        let first = s.recv().await;
        (s, first)
    };
    let page = || async {
        let request = tokio_tungstenite::connect_async(h.url("/listen/ws"));
        request.await.is_ok()
    };
    let (mut s, first) = open().await;
    assert!(matches!(first, ServerMessage::Speaker { .. }));
    let _feed = hub.share_tab();
    assert!(page().await);

    h.switch("phone-audio", false).await;
    s.expect_closed().await;
    assert!(hub.listeners().is_empty() && !hub.tab_shared());
    let (_, first) = open().await;
    let ServerMessage::Error { code, .. } = first else {
        panic!("expected an error, got {first:?}");
    };
    assert_eq!(code, ErrorCode::Unavailable);
    assert!(!page().await, "404");

    h.switch("phone-audio", true).await;
    assert!(matches!(open().await.1, ServerMessage::Speaker { .. }));
    assert!(hub.browser_key().is_some(), "the setting is kept");
}

#[tokio::test]
async fn what_was_off_before_the_start_is_off() {
    let h = start().await;
    let obs = || {
        h.plugins
            .list()
            .into_iter()
            .find(|p| p.id == "obs")
            .unwrap()
    };
    assert_eq!(obs().status, Status::Running);
    h.switch("obs", false).await;
    assert_eq!(obs().status, Status::Off);
    let deck = h.state.deck();
    assert_eq!(deck.visible().pages[0].buttons.len(), 2);
    assert_eq!(deck.get().pages[0].buttons.len(), 3);
}
