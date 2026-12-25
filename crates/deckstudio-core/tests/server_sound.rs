//! `/audio` (phones) and `/listen` (browsers).

mod support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use deckstudio_core::crypto::random_bytes;
use deckstudio_core::dashboard::DashboardStore;
use deckstudio_core::deck::{TargetOs, default_deck};
use deckstudio_core::devices::DeviceStore;
use deckstudio_core::icon_store::IconStore;
use deckstudio_core::input::RecordingBackend;
use deckstudio_core::launcher::RecordingLauncher;
use deckstudio_core::pairing::PairingManager;
use deckstudio_core::panel::panel_from_slides;
use deckstudio_core::panel_store::PanelStore;
use deckstudio_core::protocol::{AUDIO_FRAME, ClientMessage, ErrorCode, ServerMessage};
use deckstudio_core::server::{AgentState, bind, serve};
use deckstudio_core::speaker::{FRAME_SAMPLES, ListenerKind, MAX_BROWSERS, SpeakerHub};
use deckstudio_core::speaker_store::SpeakerStore;
use deckstudio_sound::SoundPlayer;
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::Message;

use support::client::{Phone, Session, Ws, connect, recv_plain};
use support::rig::Rig;
use support::sound::FakeSource;

const WAIT: Duration = Duration::from_secs(3);
const IDLE: Duration = Duration::from_millis(600);

struct Harness {
    addr: SocketAddr,
    state: AgentState,
    hub: Arc<SpeakerHub>,
    source: Arc<FakeSource>,
    _rig: Rig,
    _icons: tempfile::TempDir,
}

async fn start() -> Harness {
    start_with(FakeSource::new()).await
}

async fn start_with(source: Arc<FakeSource>) -> Harness {
    let backend = Arc::new(RecordingBackend::default());
    let rig = Rig::build(
        Some(backend.clone()),
        Arc::new(RecordingLauncher::default()),
        |_| default_deck(TargetOs::Windows),
    );
    let icons = tempfile::tempdir().unwrap();
    let dashboard = DashboardStore::in_memory();
    let panel = PanelStore::in_memory(panel_from_slides(&dashboard.slides()));
    let hub = SpeakerHub::new(source.clone(), SpeakerStore::in_memory());
    let state = AgentState::new(
        rig.deck.clone(),
        Arc::new(IconStore::open(icons.path().join("icons")).unwrap()),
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
        Arc::new(panel),
        "TEST-PC".into(),
        "0.0.0-test".into(),
    )
    .with_hello_timeout(Duration::from_millis(300))
    .with_idle_timeout(IDLE)
    .with_speaker(hub.clone());
    let listener = bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, state.clone()));
    Harness {
        addr,
        state,
        hub,
        source,
        _rig: rig,
        _icons: icons,
    }
}

impl Harness {
    fn url(&self, path: &str) -> String {
        format!("ws://{}{path}", self.addr)
    }

    async fn pair(&self, device_id: &str) -> Phone {
        let secret = self.state.pairing().start(Instant::now());
        let mut phone = Phone::new(device_id);
        phone
            .pair(&mut connect(&self.url("/ws")).await, &secret)
            .await;
        phone
    }

    /// A paired phone whose speaker is on.
    async fn speaker(&self, phone: &Phone) -> Session {
        let mut s = phone.authenticate(connect(&self.url("/audio")).await).await;
        assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
        assert_eq!(
            s.recv().await,
            ServerMessage::Speaker {
                sample_rate: 48_000,
                channels: 2,
                frame_ms: 10
            }
        );
        s
    }

    async fn browser(&self, key: &str) -> Ws {
        let mut ws = connect(&self.url("/listen/ws")).await;
        let hello = serde_json::json!({ "k": key }).to_string();
        ws.send(Message::text(hello)).await.unwrap();
        ws
    }

    /// A browser with the right link that has been let in.
    async fn listening_browser(&self) -> Ws {
        let mut ws = self.browser(&self.hub.browser_key().unwrap()).await;
        let format = frame(&mut ws).await.into_text().unwrap();
        assert_eq!(format.as_str(), r#"{"channels":2,"sampleRate":48000}"#);
        ws
    }

    async fn get(&self, path: &str) -> String {
        let mut tcp = tokio::net::TcpStream::connect(self.addr).await.unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
        tcp.write_all(request.as_bytes()).await.unwrap();
        let mut text = String::new();
        tcp.read_to_string(&mut text).await.unwrap();
        text
    }
}

/// Next frame that is not a control ping.
async fn frame(ws: &mut Ws) -> Message {
    loop {
        let got = tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("no frame")
            .expect("socket closed")
            .expect("ws error");
        if !got.is_ping() {
            return got;
        }
    }
}

async fn close_code(ws: &mut Ws) -> u16 {
    match frame(ws).await {
        Message::Close(Some(f)) => f.code.into(),
        other => panic!("expected a close with a code, got {other:?}"),
    }
}

/// The decrypted bytes of the next frame.
async fn plain(s: &mut Session) -> Vec<u8> {
    match frame(&mut s.ws).await {
        Message::Binary(b) => s.s2c.open(&b).unwrap(),
        other => panic!("unexpected frame {other:?}"),
    }
}

fn sound(value: i16) -> Vec<u8> {
    value.to_le_bytes().repeat(FRAME_SAMPLES)
}

fn sound_message(value: i16) -> Vec<u8> {
    [vec![AUDIO_FRAME], sound(value)].concat()
}

// ------------------------------------------------------------------ phones

#[tokio::test]
async fn two_phones_and_a_browser_hear_the_computer() {
    let h = start().await;
    h.hub.set_browser_enabled(true).unwrap();
    let mut a = h.speaker(&h.pair("a").await).await;
    let mut b = h.speaker(&h.pair("b").await).await;
    let mut web = h.listening_browser().await;
    h.source.play_frame(1234);
    assert_eq!(plain(&mut a).await, sound_message(1234));
    assert_eq!(plain(&mut b).await, sound_message(1234));
    assert_eq!(frame(&mut web).await.into_data(), sound(1234));
    assert_eq!(h.state.connected(), 0, "speakers are not decks");
    assert_eq!(h.hub.listeners().len(), 3);
}

#[tokio::test]
async fn the_volume_of_one_phone_changes_while_it_plays() {
    let h = start().await;
    let mut a = h.speaker(&h.pair("a").await).await;
    let mut b = h.speaker(&h.pair("b").await).await;
    h.hub.set_volume("a", 50).unwrap();
    h.source.play_frame(1000);
    assert_eq!(plain(&mut a).await, sound_message(500));
    assert_eq!(plain(&mut b).await, sound_message(1000));
}

#[tokio::test]
async fn an_unpaired_phone_hears_nothing() {
    let h = start().await;
    let mut stranger = Phone::new("a");
    stranger.token = Some(random_bytes());
    let mut ws = connect(&h.url("/audio")).await;
    support::client::send_plain(
        &mut ws,
        &support::client::hello_message("a", &random_bytes()),
    )
    .await;
    assert!(matches!(
        recv_plain(&mut ws).await,
        ServerMessage::Error {
            code: ErrorCode::UnknownDevice,
            ..
        }
    ));

    h.pair("a").await;
    let mut s = stranger.authenticate(connect(&h.url("/audio")).await).await;
    assert!(matches!(
        recv_plain(&mut s.ws).await,
        ServerMessage::Error {
            code: ErrorCode::AuthFailed,
            ..
        }
    ));
    assert!(h.hub.listeners().is_empty());
}

#[tokio::test]
async fn revoking_or_pairing_again_ends_the_speaker_at_once() {
    let h = start().await;
    let mut s = h.speaker(&h.pair("a").await).await;
    h.hub.set_volume("a", 30).unwrap();
    let again = h.pair("a").await;
    s.expect_closed().await;
    assert_eq!(h.hub.volume("a"), 30, "the same phone keeps its volume");

    let mut s = h.speaker(&again).await;
    assert!(h.state.revoke_device("a").unwrap());
    s.expect_closed().await;
    assert_eq!(h.hub.volume("a"), 100);
}

#[tokio::test]
async fn disconnecting_on_the_computer_tells_the_phone_to_stay_away() {
    let h = start().await;
    let mut s = h.speaker(&h.pair("a").await).await;
    assert!(h.hub.disconnect(h.hub.listeners()[0].id));
    assert_eq!(s.recv().await, ServerMessage::SpeakerStop {});
    s.expect_closed().await;
}

#[tokio::test]
async fn a_phone_that_missed_the_disconnect_is_told_on_its_next_connection() {
    let h = start().await;
    let phone = h.pair("a").await;
    // Sent away while no session could tell it.
    let lost = h
        .hub
        .join(ListenerKind::Phone {
            device_id: "a".into(),
        })
        .unwrap();
    assert!(h.hub.disconnect(lost.id()));
    drop(lost);

    let mut s = phone.authenticate(connect(&h.url("/audio")).await).await;
    assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
    assert_eq!(s.recv().await, ServerMessage::SpeakerStop {});
    s.expect_closed().await;
    h.speaker(&phone).await; // the user tapped the widget again
}

#[tokio::test]
async fn quitting_ends_the_speaker_without_that_message() {
    let h = start().await;
    let mut s = h.speaker(&h.pair("a").await).await;
    h.state.shutdown();
    s.expect_closed().await;
}

#[tokio::test]
async fn a_computer_that_cannot_capture_says_so() {
    let h = start_with(FakeSource::unsupported()).await;
    let phone = h.pair("a").await;
    let mut s = phone.authenticate(connect(&h.url("/audio")).await).await;
    assert!(matches!(s.recv().await, ServerMessage::Welcome { .. }));
    assert!(matches!(
        s.recv().await,
        ServerMessage::Error {
            code: ErrorCode::Unavailable,
            ..
        }
    ));
    s.expect_closed().await;
}

#[tokio::test]
async fn pings_keep_a_silent_speaker_open_and_nothing_else_is_accepted() {
    let h = start().await;
    let mut s = h.speaker(&h.pair("a").await).await;
    for t in 0..4 {
        tokio::time::sleep(IDLE / 2).await;
        s.send(&ClientMessage::Ping { t }).await;
        assert_eq!(s.recv().await, ServerMessage::Pong { t });
    }
    s.send(&ClientMessage::Press {
        button_id: "ptt".into(),
        page_id: None,
    })
    .await;
    assert!(matches!(
        s.recv().await,
        ServerMessage::Error {
            code: ErrorCode::BadMessage,
            ..
        }
    ));
    // Sound does not count as a sign of life, only the phone's own messages do.
    tokio::time::sleep(IDLE / 2).await;
    h.source.play_frame(1);
    plain(&mut s).await;
    s.expect_closed().await;
}

// ---------------------------------------------------------------- browsers

#[tokio::test]
async fn browser_listening_is_off_until_turned_on() {
    let h = start().await;
    assert!(h.get("/listen").await.starts_with("HTTP/1.1 404"));
    let ws = tokio_tungstenite::connect_async(h.url("/listen/ws")).await;
    assert!(ws.is_err(), "404 instead of an upgrade");

    h.hub.set_browser_enabled(true).unwrap();
    let page = h.get("/listen").await;
    assert!(page.starts_with("HTTP/1.1 200"));
    let head = page.split("\r\n\r\n").next().unwrap().to_lowercase();
    assert!(head.contains("content-security-policy: default-src 'none'; script-src"));
    assert!(head.contains("cache-control: no-store"));
    let key = h.hub.browser_key().unwrap();
    assert!(
        !page.contains(&key),
        "the page must not give the secret away"
    );
}

#[tokio::test]
async fn a_browser_without_the_secret_hears_nothing() {
    let h = start().await;
    h.hub.set_browser_enabled(true).unwrap();
    for key in ["", "wrong"] {
        assert_eq!(close_code(&mut h.browser(key).await).await, 4401);
    }
    let mut silent = connect(&h.url("/listen/ws")).await;
    assert_eq!(close_code(&mut silent).await, 4401);
    assert!(h.hub.listeners().is_empty());
}

#[tokio::test]
async fn browsers_are_cut_off_when_the_link_changes_or_is_turned_off() {
    let h = start().await;
    h.hub.set_browser_enabled(true).unwrap();
    let mut web = h.listening_browser().await;
    h.hub.new_browser_key().unwrap();
    assert_eq!(close_code(&mut web).await, 4401);

    let mut web = h.listening_browser().await;
    h.hub.set_browser_enabled(false).unwrap();
    assert_eq!(close_code(&mut web).await, 4401);
}

#[tokio::test]
async fn a_disconnected_browser_and_one_too_many_are_told_so() {
    let h = start().await;
    h.hub.set_browser_enabled(true).unwrap();
    let mut open = Vec::new();
    for _ in 0..MAX_BROWSERS {
        open.push(h.listening_browser().await);
    }
    let key = h.hub.browser_key().unwrap();
    assert_eq!(close_code(&mut h.browser(&key).await).await, 4429);

    let first = &h.hub.listeners()[0];
    assert_eq!(
        first.kind,
        ListenerKind::Browser {
            ip: "127.0.0.1".into()
        }
    );
    assert!(h.hub.disconnect(first.id));
    assert_eq!(close_code(&mut open[0]).await, 4000);
}

// ------------------------------------------------------------- browser tab

impl Harness {
    async fn tab(&self, key: &str) -> Ws {
        let mut ws = connect(&self.url("/tab/ws")).await;
        let hello = serde_json::json!({ "k": key }).to_string();
        ws.send(Message::text(hello)).await.unwrap();
        ws
    }

    /// A page that is allowed to send its tab.
    async fn sending_tab(&self) -> Ws {
        let mut ws = self.tab(self.hub.tab_key()).await;
        let status = frame(&mut ws).await.into_text().unwrap();
        assert!(status.starts_with(r#"{"listening":"#));
        ws
    }
}

#[tokio::test]
async fn a_phone_hears_the_chosen_tab_until_it_is_closed() {
    let h = start().await;
    let mut a = h.speaker(&h.pair("a").await).await;
    let mut tab = h.sending_tab().await;
    tab.send(Message::binary(vec![1, 2, 3])).await.unwrap(); // half a sample: ignored
    tab.send(Message::binary(sound(77))).await.unwrap();
    assert_eq!(plain(&mut a).await, sound_message(77));
    tab.close(None).await.unwrap();
    while h.hub.tab_shared() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    h.source.play_frame(5);
    assert_eq!(plain(&mut a).await, sound_message(5));
}

#[tokio::test]
async fn a_tab_is_told_whether_anyone_hears_it() {
    let h = start().await;
    let mut tab = h.tab(h.hub.tab_key()).await;
    let status = frame(&mut tab).await.into_text().unwrap();
    assert_eq!(status.as_str(), r#"{"listening":false}"#);
    let _phone = h.speaker(&h.pair("a").await).await;
    tab.send(Message::binary(sound(1))).await.unwrap();
    let status = frame(&mut tab).await.into_text().unwrap();
    assert_eq!(status.as_str(), r#"{"listening":true}"#);
}

#[tokio::test]
async fn the_computer_asks_a_connected_phone_to_turn_its_speaker_on() {
    let h = start().await;
    let phone = h.pair("a").await;
    assert!(!h.state.start_speaker("a"), "not connected yet");
    // Sent away a moment ago: that no longer counts.
    let kind = ListenerKind::Phone {
        device_id: "a".into(),
    };
    let away = h.hub.join(kind).unwrap();
    h.hub.disconnect(away.id());
    drop(away);

    let mut deck = phone.connect_and_login(&h.url("/ws")).await;
    assert!(h.state.start_speaker("a"));
    while deck.recv().await != (ServerMessage::SpeakerStart {}) {}
    h.speaker(&phone).await;
}

#[tokio::test]
async fn a_website_cannot_send_sound_to_the_phones() {
    let h = start().await;
    let page = h.get("/tab").await;
    assert!(page.starts_with("HTTP/1.1 200"));
    assert!(
        !page.contains(h.hub.tab_key()),
        "any site can read nothing, but be sure"
    );
    assert_eq!(close_code(&mut h.tab("guess").await).await, 4401);
    assert!(!h.hub.tab_shared());
}

#[tokio::test]
async fn a_tab_is_told_why_it_ended() {
    let h = start().await;
    let mut old = h.sending_tab().await;
    let mut new = h.sending_tab().await;
    old.send(Message::binary(sound(1))).await.unwrap();
    assert_eq!(close_code(&mut old).await, 4409);
    h.hub.stop_tab();
    new.send(Message::binary(sound(1))).await.unwrap();
    assert_eq!(close_code(&mut new).await, 4000);
}
