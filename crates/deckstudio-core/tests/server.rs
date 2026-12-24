mod support;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use deckstudio_core::crypto::{Key32, Nonce16, b64e, random_bytes};
use deckstudio_core::dashboard::DashboardStore;
use deckstudio_core::dashboard::SlideSetting;
use deckstudio_core::devices::DeviceStore;
use deckstudio_core::icon_store::IconStore;
use deckstudio_core::input::{InputBackend, InputError, InputEvent, RecordingBackend};
use deckstudio_core::keys::Key;
use deckstudio_core::pairing::PairingManager;
use deckstudio_core::panel::{PanelConfig, page_from_template, panel_from_slides};
use deckstudio_core::panel_store::PanelStore;
use deckstudio_core::protocol::{
    AlertSettings, ClientMessage, CpuStats, ErrorCode, MediaCmd, MediaMessage, MediaTrack,
    NetStats, PanelMessage, ProcEntry, ProcsMessage, RamStats, ServerMessage, SlideId, StatsPoint,
    StatsSnapshot, WeatherDay, WeatherMessage, WeatherNow, WeatherPlace,
};
use deckstudio_core::server::{APP_PATH, AgentEvent, AgentState, BindError, bind, router, serve};
use deckstudio_sound::SoundPlayer;
use futures_util::SinkExt;
use tokio_tungstenite::tungstenite::Message;

use support::client::{
    Phone, Session, connect, expect_closed, hello_message, hello_with_protocol, recv_plain,
    send_plain,
};
use support::rig::Rig;

struct Harness {
    url: String,
    backend: Arc<RecordingBackend>,
    state: AgentState,
    rig: Rig,
    _icons_dir: tempfile::TempDir,
}

async fn start() -> Harness {
    start_with(|s| s).await
}

async fn start_with(f: impl FnOnce(AgentState) -> AgentState) -> Harness {
    start_with_store(Arc::new(DeviceStore::in_memory()), f).await
}

async fn start_with_store(
    devices: Arc<DeviceStore>,
    f: impl FnOnce(AgentState) -> AgentState,
) -> Harness {
    let backend = Arc::new(RecordingBackend::default());
    start_with_backend(devices, backend.clone(), backend, f).await
}

/// `recording` is what the harness reports; `input` is what the agent actually drives
/// (the same backend, or a wrapper around it).
async fn start_with_backend(
    devices: Arc<DeviceStore>,
    recording: Arc<RecordingBackend>,
    input: Arc<dyn InputBackend>,
    f: impl FnOnce(AgentState) -> AgentState,
) -> Harness {
    let rig = Rig::build(
        Some(recording),
        Arc::new(deckstudio_core::launcher::RecordingLauncher::default()),
        |_| deckstudio_core::deck::default_deck(deckstudio_core::deck::TargetOs::Windows),
    );
    start_rig(devices, rig, input, f).await
}

/// Serves the deck, launcher and sound fakes of `rig`.
async fn start_rig(
    devices: Arc<DeviceStore>,
    rig: Rig,
    input: Arc<dyn InputBackend>,
    f: impl FnOnce(AgentState) -> AgentState,
) -> Harness {
    let icons_dir = tempfile::tempdir().unwrap();
    let icons = Arc::new(IconStore::open(icons_dir.path().join("icons")).unwrap());
    let dashboard = DashboardStore::in_memory();
    let panel = PanelStore::in_memory(panel_from_slides(&dashboard.slides()));
    let state = AgentState::new(
        rig.deck.clone(),
        icons,
        input,
        rig.launcher.clone(),
        Arc::new(SoundPlayer::new(rig.out.clone())),
        rig.sound_store.clone(),
        rig.hub.clone(),
        rig.obs.clone(),
        rig.audio.clone(),
        devices,
        Arc::new(PairingManager::new()),
        Arc::new(dashboard),
        Arc::new(panel),
        "TEST-PC".into(),
        "0.0.0-test".into(),
    )
    .with_hello_timeout(Duration::from_millis(200));
    let state = f(state);
    let listener = bind("127.0.0.1:0".parse::<SocketAddr>().unwrap())
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(serve(listener, state.clone()));
    Harness {
        url: format!("ws://{addr}/ws"),
        backend: rig.backend.clone(),
        state,
        rig,
        _icons_dir: icons_dir,
    }
}

impl Harness {
    /// Starts a pairing session and pairs a new phone over its own connection.
    async fn pair_phone(&self, device_id: &str) -> Phone {
        let secret = self.state.pairing().start(Instant::now());
        let mut ws = connect(&self.url).await;
        let mut phone = Phone::new(device_id);
        phone.pair(&mut ws, &secret).await;
        drop(ws);
        phone
    }

    async fn login(&self, device_id: &str) -> (Phone, Session) {
        let phone = self.pair_phone(device_id).await;
        let session = phone.connect_and_login(&self.url).await;
        (phone, session)
    }
}

fn nonce_c() -> Nonce16 {
    random_bytes()
}

async fn eventually(mut cond: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(1), async {
        while !cond() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("condition not met within 1 s");
}

/// Like [`eventually`] but with room for a loaded CI machine.
async fn eventually_long(mut cond: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !cond() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("condition not met within 5 s");
}

/// Ordered barrier: an unknown button is dispatched behind everything queued before it, so
/// its `unknownButton` error means all earlier input has been handled.
async fn barrier(session: &mut Session) {
    session.send(&press("nope")).await;
    match recv_skipping_state(session).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::UnknownButton),
        other => panic!("expected unknownButton barrier, got {other:?}"),
    }
}

/// Next message that is not a `state` push (the hub may change under an action).
async fn recv_skipping_state(session: &mut Session) -> ServerMessage {
    loop {
        match session.recv().await {
            ServerMessage::State { .. } => {}
            other => return other,
        }
    }
}

fn ptt_down_up() -> Vec<InputEvent> {
    vec![InputEvent::Down(Key::F(13)), InputEvent::Up(Key::F(13))]
}

fn press(id: &str) -> ClientMessage {
    ClientMessage::Press {
        button_id: id.into(),
        page_id: None,
    }
}

fn release(id: &str) -> ClientMessage {
    ClientMessage::Release {
        button_id: id.into(),
        page_id: None,
    }
}

async fn expect_error(ws: &mut support::client::Ws, expected: ErrorCode) {
    match recv_plain(ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, expected),
        other => panic!("expected error {expected:?}, got {other:?}"),
    }
    expect_closed(ws).await;
}

// ---------------------------------------------------------------- happy paths

#[tokio::test]
async fn pair_then_hello_auth_gets_encrypted_welcome_and_layout() {
    let h = start().await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    let mut phone = Phone::new("dev1");
    let paired_agent_id = phone.pair(&mut ws, &secret).await;
    assert_eq!(paired_agent_id, h.state.devices().agent_id());

    // Same socket continues with hello → challenge → auth.
    let mut session = phone.authenticate(ws).await;
    match session.recv().await {
        ServerMessage::Welcome {
            agent_name,
            agent_version,
            agent_id,
        } => {
            assert_eq!(agent_name, "TEST-PC");
            assert_eq!(agent_version, "0.0.0-test");
            assert_eq!(agent_id, h.state.devices().agent_id());
        }
        other => panic!("expected welcome, got {other:?}"),
    }
    match session.recv().await {
        ServerMessage::Layout(l) => {
            assert_eq!(l.page_id, "main");
            assert_eq!(l.buttons.len(), 6);
        }
        other => panic!("expected layout, got {other:?}"),
    }
    let stored = h.state.devices().get("dev1").unwrap();
    assert_eq!(stored.name, "Test Phone");
    assert_eq!(Some(stored.token), phone.token);
}

#[tokio::test]
async fn known_device_connects_without_pairing() {
    let h = start().await;
    let phone = h.pair_phone("dev1").await;
    assert_eq!(h.state.devices().get("dev1").unwrap().last_seen, None);
    let mut session = phone.connect_and_login(&h.url).await;
    assert_eq!(h.state.connected(), 1);
    assert_eq!(h.state.connected_devices(), vec!["dev1".to_owned()]);
    assert!(h.state.devices().get("dev1").unwrap().last_seen.is_some());
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
}

#[tokio::test]
async fn press_release_types_chord() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("copy")).await;
    session.send(&release("copy")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await; // barrier: processed in order
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    eventually_long(|| {
        h.backend.events()
            == vec![
                InputEvent::Down(Key::Ctrl),
                InputEvent::Down(Key::Char('c')),
                InputEvent::Up(Key::Char('c')),
                InputEvent::Up(Key::Ctrl),
            ]
    })
    .await;
}

#[tokio::test]
async fn cancel_message_over_session_runs_nothing() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("copy")).await;
    session
        .send(&ClientMessage::Cancel {
            button_id: "copy".into(),
            page_id: None,
        })
        .await;
    session.send(&release("copy")).await;
    barrier(&mut session).await;
    assert!(h.backend.events().is_empty());
}

#[tokio::test]
async fn ping_echoes_t() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&ClientMessage::Ping { t: 42 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 42 });
}

#[tokio::test]
async fn unknown_button_keeps_connection() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("abc")).await;
    match session.recv().await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::UnknownButton),
        other => panic!("expected error, got {other:?}"),
    }
    session.send(&ClientMessage::Ping { t: 7 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 7 });
    assert!(h.backend.events().is_empty());
}

#[tokio::test]
async fn malformed_json_in_valid_frame_keeps_connection() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    // A correctly encrypted frame whose plaintext is not a protocol message.
    let frame = session.c2s.seal(b"not json").unwrap();
    session.send_raw_binary(frame).await;
    match session.recv().await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    session.send(&ClientMessage::Ping { t: 3 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 3 });
    assert!(h.backend.events().is_empty());
}

#[tokio::test]
async fn second_hello_in_encrypted_phase_is_bad_message() {
    let h = start().await;
    let (phone, mut session) = h.login("dev1").await;
    session
        .send(&hello_message(&phone.device_id, &nonce_c()))
        .await;
    match session.recv().await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    session.send(&ClientMessage::Ping { t: 6 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 6 });
}

// ------------------------------------------------------------ handshake errors

#[tokio::test]
async fn v1_hello_gets_unsupported_protocol_and_close() {
    let h = start().await;
    h.pair_phone("dev1").await;
    for protocol in [1, 99] {
        let mut ws = connect(&h.url).await;
        send_plain(&mut ws, &hello_with_protocol(protocol, "dev1", &nonce_c())).await;
        expect_error(&mut ws, ErrorCode::UnsupportedProtocol).await;
    }
    assert_eq!(h.state.connected(), 0);
}

/// The literal phase-1 `client.hello.json` (no `nonceC`): a real v1 client must get
/// `unsupportedProtocol`, not `helloRequired`.
const PHASE1_HELLO: &str = r#"{"type":"hello","protocol":1,"deviceId":"7d9f3c2e-1b4a-4c8e-9f00-2a6b5d1e3c47","appVersion":"0.1.0","screen":{"width":1280,"height":720}}"#;

#[tokio::test]
async fn literal_phase1_hello_gets_unsupported_protocol_and_close() {
    let h = start().await;
    let mut ws = connect(&h.url).await;
    ws.send(Message::text(PHASE1_HELLO)).await.unwrap();
    expect_error(&mut ws, ErrorCode::UnsupportedProtocol).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn protocol2_hello_without_nonce_c_is_bad_message_and_close() {
    let h = start().await;
    h.pair_phone("dev1").await;
    let mut ws = connect(&h.url).await;
    let hello = r#"{"type":"hello","protocol":2,"deviceId":"dev1","appVersion":"0.1.0","screen":{"width":1280,"height":720}}"#;
    ws.send(Message::text(hello)).await.unwrap();
    expect_error(&mut ws, ErrorCode::BadMessage).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn unknown_device_gets_unknown_device_and_close() {
    let h = start().await;
    let mut ws = connect(&h.url).await;
    send_plain(&mut ws, &hello_message("stranger", &nonce_c())).await;
    expect_error(&mut ws, ErrorCode::UnknownDevice).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn hello_with_bad_nonce_length_is_bad_message_and_close() {
    let h = start().await;
    h.pair_phone("dev1").await;
    let mut ws = connect(&h.url).await;
    let ClientMessage::Hello {
        protocol,
        device_id,
        app_version,
        screen,
        ..
    } = hello_message("dev1", &nonce_c())
    else {
        unreachable!()
    };
    send_plain(
        &mut ws,
        &ClientMessage::Hello {
            protocol,
            device_id,
            app_version,
            screen,
            nonce_c: b64e(&[7u8; 8]),
        },
    )
    .await;
    expect_error(&mut ws, ErrorCode::BadMessage).await;
}

#[tokio::test]
async fn wrong_mac_gets_auth_failed_and_close() {
    let h = start().await;
    let mut phone = h.pair_phone("dev1").await;
    phone.token = Some(Key32::from([9u8; 32])); // phone derived the wrong token
    let mut session = phone.authenticate(connect(&h.url).await).await;
    expect_error(&mut session.ws, ErrorCode::AuthFailed).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn bad_pair_proof_gets_pairing_failed() {
    let h = start().await;
    h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    let wrong_secret = [3u8; 32];
    send_plain(
        &mut ws,
        &support::client::pair_message(&wrong_secret, "dev1", "Phone"),
    )
    .await;
    expect_error(&mut ws, ErrorCode::PairingFailed).await;
    assert!(h.state.devices().get("dev1").is_none());
}

#[tokio::test]
async fn bad_proof_does_not_burn_the_secret() {
    let h = start().await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    send_plain(
        &mut ws,
        &support::client::pair_message(&[3u8; 32], "dev1", "Phone"),
    )
    .await;
    expect_error(&mut ws, ErrorCode::PairingFailed).await;
    let mut ws = connect(&h.url).await;
    Phone::new("dev1").pair(&mut ws, &secret).await;
}

#[tokio::test]
async fn pair_without_active_pairing_fails() {
    let h = start().await;
    let mut ws = connect(&h.url).await;
    send_plain(
        &mut ws,
        &support::client::pair_message(&[1u8; 32], "dev1", "Phone"),
    )
    .await;
    expect_error(&mut ws, ErrorCode::PairingFailed).await;
}

#[tokio::test]
async fn pair_with_malformed_nonce_or_proof_fails() {
    let h = start().await;
    h.state.pairing().start(Instant::now());
    for (nonce, proof) in [("!!", "AAAA"), (&b64e(&[1u8; 16]), "***"), ("AAAA", "AAAA")] {
        let mut ws = connect(&h.url).await;
        send_plain(
            &mut ws,
            &ClientMessage::Pair {
                device_id: "dev1".into(),
                device_name: "P".into(),
                nonce: nonce.to_owned(),
                proof: proof.to_owned(),
            },
        )
        .await;
        expect_error(&mut ws, ErrorCode::PairingFailed).await;
    }
}

#[tokio::test]
async fn second_pair_with_same_secret_fails() {
    let h = start().await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws1 = connect(&h.url).await;
    Phone::new("phone-a").pair(&mut ws1, &secret).await;

    let mut ws2 = connect(&h.url).await;
    send_plain(
        &mut ws2,
        &support::client::pair_message(&secret, "phone-b", "Second"),
    )
    .await;
    expect_error(&mut ws2, ErrorCode::PairingFailed).await;
    assert!(h.state.devices().get("phone-b").is_none());
    assert!(h.state.devices().get("phone-a").is_some());
}

#[cfg(unix)]
#[tokio::test]
async fn pair_store_write_failure_gets_pairing_failed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("cfg");
    let store = Arc::new(DeviceStore::load_or_create(sub.join("devices.json")).unwrap());
    let h = start_with_store(store, |s| s).await;
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o500)).unwrap();
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    send_plain(
        &mut ws,
        &support::client::pair_message(&secret, "dev1", "Phone"),
    )
    .await;
    let result = recv_plain(&mut ws).await;
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o700)).unwrap();
    match result {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::PairingFailed),
        other => panic!("expected pairingFailed, got {other:?}"),
    }
    expect_closed(&mut ws).await;
    assert!(h.state.devices().get("dev1").is_none());
}

#[tokio::test]
async fn first_message_must_be_pair_or_hello() {
    let h = start().await;
    let mut ws = connect(&h.url).await;
    send_plain(&mut ws, &ClientMessage::Ping { t: 1 }).await;
    expect_error(&mut ws, ErrorCode::HelloRequired).await;

    let mut ws = connect(&h.url).await;
    ws.send(Message::text("not json")).await.unwrap();
    expect_error(&mut ws, ErrorCode::HelloRequired).await;

    let mut ws = connect(&h.url).await;
    ws.send(Message::binary(vec![1u8, 2, 3])).await.unwrap();
    expect_error(&mut ws, ErrorCode::HelloRequired).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn after_paired_anything_but_hello_is_hello_required() {
    let h = start().await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    Phone::new("dev1").pair(&mut ws, &secret).await;
    send_plain(&mut ws, &ClientMessage::Ping { t: 1 }).await;
    expect_error(&mut ws, ErrorCode::HelloRequired).await;
}

#[tokio::test]
async fn where_auth_is_expected_anything_else_is_auth_failed() {
    let h = start().await;
    h.pair_phone("dev1").await;
    let cases: Vec<(&str, Message)> = vec![
        (
            "ping",
            Message::text(serde_json::to_string(&ClientMessage::Ping { t: 1 }).unwrap()),
        ),
        ("malformed json", Message::text("{{{")),
        ("binary", Message::binary(vec![0u8; 32])),
        (
            "second hello",
            Message::text(serde_json::to_string(&hello_message("dev1", &nonce_c())).unwrap()),
        ),
    ];
    for (_name, frame) in cases {
        let mut ws = connect(&h.url).await;
        send_plain(&mut ws, &hello_message("dev1", &nonce_c())).await;
        assert!(matches!(
            recv_plain(&mut ws).await,
            ServerMessage::Challenge { .. }
        ));
        ws.send(frame).await.unwrap();
        expect_error(&mut ws, ErrorCode::AuthFailed).await;
    }
    assert_eq!(h.state.connected(), 0);
    assert!(h.backend.events().is_empty());
}

#[tokio::test]
async fn auth_timeout_closes() {
    let h = start().await;
    h.pair_phone("dev1").await;
    let mut ws = connect(&h.url).await;
    send_plain(&mut ws, &hello_message("dev1", &nonce_c())).await;
    assert!(matches!(
        recv_plain(&mut ws).await,
        ServerMessage::Challenge { .. }
    ));
    // No auth: the agent gives up after the (200 ms) handshake deadline, silently.
    expect_closed(&mut ws).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn silent_client_times_out() {
    let h = start().await;
    let mut ws = connect(&h.url).await;
    expect_closed(&mut ws).await;
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn hello_after_paired_times_out() {
    let h = start().await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    Phone::new("dev1").pair(&mut ws, &secret).await;
    expect_closed(&mut ws).await;
}

// ------------------------------------------------- encrypted-phase attacks

#[tokio::test]
async fn replayed_frame_closes_session() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    // `ptt` is a hold button: a replayed *press* would be a visible action if accepted.
    let press_frame = session.send(&press("ptt")).await;
    session.send(&release("ptt")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    eventually_long(|| h.backend.events() == ptt_down_up()).await;

    session.send_raw_binary(press_frame).await; // replay
    session.expect_closed().await; // no error frame, just a close
    eventually(|| h.state.connected() == 0).await;
    assert_eq!(h.backend.events(), ptt_down_up(), "replay must not act");
}

#[tokio::test]
async fn tampered_frame_closes_session_and_releases_keys() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;

    let mut frame = session
        .c2s
        .seal(&serde_json::to_vec(&release("ptt")).unwrap())
        .unwrap();
    frame[0] ^= 0x01;
    session.send_raw_binary(frame).await;
    session.expect_closed().await;
    eventually(|| h.backend.events() == ptt_down_up() && h.state.connected() == 0).await;
}

#[tokio::test]
async fn garbage_and_short_binary_frames_close_session() {
    let h = start().await;
    for bytes in [vec![], vec![1u8, 2, 3], vec![0u8; 64]] {
        let (_, mut session) = h.login("dev1").await;
        session.send_raw_binary(bytes).await;
        session.expect_closed().await;
        eventually(|| h.state.connected() == 0).await;
    }
    assert!(h.backend.events().is_empty());
}

#[tokio::test]
async fn text_frame_after_auth_closes_session() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    // A plain, well-formed message is not acceptable in the encrypted phase.
    session
        .send_text(&serde_json::to_string(&ClientMessage::Ping { t: 2 }).unwrap())
        .await;
    session.expect_closed().await;
    eventually(|| h.backend.events() == ptt_down_up() && h.state.connected() == 0).await;
}

#[tokio::test]
async fn frame_from_another_session_does_not_decrypt() {
    let h = start().await;
    let (_, mut a) = h.login("dev-a").await;
    let (_, mut b) = h.login("dev-b").await;
    // Both sessions are at counter 0 for c2s; a frame sealed for A must not work on B.
    let frame_for_a = a.send(&press("copy")).await;
    b.send_raw_binary(frame_for_a).await;
    b.expect_closed().await;
}

// ---------------------------------------------------------- lifetime & release

#[tokio::test]
async fn hold_press_then_drop_releases_keys() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;
    drop(session);
    eventually(|| h.backend.events() == ptt_down_up()).await;
}

#[tokio::test]
async fn shutdown_releases_held_keys_and_closes_sessions() {
    let h = start().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;

    h.state.shutdown();
    tokio::time::timeout(Duration::from_millis(500), async {
        while h.state.connected() != 0 || h.backend.events() != ptt_down_up() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("shutdown must release the key and drop the session within 500 ms");
    session.expect_closed().await;
}

#[tokio::test]
async fn shutdown_refuses_new_sessions() {
    let h = start().await;
    let phone = h.pair_phone("dev1").await;
    h.state.shutdown();
    let mut session = phone.authenticate(connect(&h.url).await).await;
    session.expect_closed().await; // closed without a welcome
    assert_eq!(h.state.connected(), 0);
}

#[tokio::test]
async fn connected_counts_sessions() {
    let h = start().await;
    let phone = h.pair_phone("dev1").await;
    assert_eq!(h.state.connected(), 0);
    let session = phone.connect_and_login(&h.url).await;
    assert_eq!(h.state.connected(), 1);
    drop(session);
    eventually(|| h.state.connected() == 0).await;
    assert!(h.state.connected_devices().is_empty());
}

#[tokio::test]
async fn idle_session_closes_after_timeout() {
    let h = start_with(|s| s.with_idle_timeout(Duration::from_millis(200))).await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    // Stay silent (socket kept open): the agent must give up on its own.
    eventually(|| h.backend.events() == ptt_down_up() && h.state.connected() == 0).await;
    session.expect_closed().await;
}

#[tokio::test]
async fn pinging_client_stays_connected_past_idle_timeout() {
    let h = start_with(|s| s.with_idle_timeout(Duration::from_millis(500))).await;
    let (_, mut session) = h.login("dev1").await;
    // 12 pings x 60 ms = 720 ms of traffic, well past the 500 ms idle timeout.
    for t in 0..12 {
        tokio::time::sleep(Duration::from_millis(60)).await;
        session.send(&ClientMessage::Ping { t }).await;
        assert_eq!(session.recv().await, ServerMessage::Pong { t });
    }
    assert_eq!(h.state.connected(), 1);
}

#[tokio::test]
async fn revoking_connected_device_closes_session_and_releases_keys() {
    let h = start().await;
    let (phone, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    session.send(&ClientMessage::Ping { t: 1 }).await;
    assert_eq!(session.recv().await, ServerMessage::Pong { t: 1 });
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;

    assert!(h.state.revoke_device("dev1").unwrap());
    tokio::time::timeout(Duration::from_millis(500), session.expect_closed())
        .await
        .expect("session not closed within 500 ms of revoke");
    eventually(|| h.backend.events() == ptt_down_up() && h.state.connected() == 0).await;
    assert!(h.state.connected_devices().is_empty());
    assert!(h.state.devices().get("dev1").is_none());

    // Next connection of the revoked phone is told it is unknown.
    let mut ws = connect(&h.url).await;
    send_plain(&mut ws, &hello_message(&phone.device_id, &nonce_c())).await;
    expect_error(&mut ws, ErrorCode::UnknownDevice).await;
}

#[tokio::test]
async fn revoke_between_challenge_and_auth_gives_no_session() {
    use deckstudio_core::crypto::{auth_mac, b64d_array};
    let h = start().await;
    let phone = h.pair_phone("dev1").await;
    let mut ws = connect(&h.url).await;
    let nc = nonce_c();
    send_plain(&mut ws, &hello_message("dev1", &nc)).await;
    let ServerMessage::Challenge { nonce_s } = recv_plain(&mut ws).await else {
        panic!("expected challenge");
    };
    let ns = b64d_array::<16>(&nonce_s).unwrap();
    // Handshake is mid-flight (token already looked up) when the device is revoked.
    assert!(h.state.revoke_device("dev1").unwrap());
    send_plain(
        &mut ws,
        &ClientMessage::Auth {
            mac: b64e(&auth_mac(&phone.token.unwrap(), &nc, &ns)),
        },
    )
    .await;
    // Correct mac, but no welcome and no session: the socket just closes.
    expect_closed(&mut ws).await;
    assert_eq!(h.state.connected(), 0);
    assert!(h.state.connected_devices().is_empty());
    assert!(h.backend.events().is_empty());
}

/// Records through `inner`, but the very first call blocks until [`GatedBackend::open`].
struct GatedBackend {
    inner: Arc<RecordingBackend>,
    entered: AtomicBool,
    open: Mutex<bool>,
    opened: Condvar,
}

impl GatedBackend {
    fn new(inner: Arc<RecordingBackend>) -> Self {
        Self {
            inner,
            entered: AtomicBool::new(false),
            open: Mutex::new(false),
            opened: Condvar::new(),
        }
    }

    fn gate(&self) {
        if self.entered.swap(true, Ordering::SeqCst) {
            return; // only the first dispatched call waits
        }
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }
}

impl InputBackend for GatedBackend {
    fn key_down(&self, key: Key) -> Result<(), InputError> {
        self.gate();
        self.inner.key_down(key)
    }
    fn key_up(&self, key: Key) -> Result<(), InputError> {
        self.gate();
        self.inner.key_up(key)
    }
    fn type_text(&self, text: &str) -> Result<(), InputError> {
        self.gate();
        self.inner.type_text(text)
    }
    fn media(&self, key: deckstudio_core::deck::MediaKey) -> Result<(), InputError> {
        self.gate();
        self.inner.media(key)
    }
}

// The backend blocks a worker thread, so the runtime needs a second one for the test itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn revoke_with_buffered_presses_stops_dispatching() {
    let recording = Arc::new(RecordingBackend::default());
    let gated = Arc::new(GatedBackend::new(recording.clone()));
    let h = start_with_backend(
        Arc::new(DeviceStore::in_memory()),
        recording,
        gated.clone(),
        |s| s,
    )
    .await;
    let (_, mut session) = h.login("dev1").await;
    // Pipeline a burst of taps (each release types a ctrl+c chord).
    for _ in 0..20 {
        session.send(&press("copy")).await;
        session.send(&release("copy")).await;
    }
    // The session is now inside its first dispatch, blocked in the backend.
    eventually_long(|| gated.entered.load(Ordering::SeqCst)).await;
    assert!(
        h.backend.events().is_empty(),
        "gate must hold the first call"
    );

    assert!(h.state.revoke_device("dev1").unwrap());
    gated.open(); // the tap that was already in flight may finish; nothing after it may run

    session.expect_closed().await;
    eventually_long(|| h.state.connected() == 0).await;
    // The in-flight dispatch runs on the blocking pool and outlives the session task: wait for
    // it, then give a stray later tap time to (wrongly) appear.
    eventually_long(|| h.backend.events().len() >= 4).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        h.backend.events(),
        vec![
            InputEvent::Down(Key::Ctrl),
            InputEvent::Down(Key::Char('c')),
            InputEvent::Up(Key::Char('c')),
            InputEvent::Up(Key::Ctrl),
        ],
        "only the in-flight tap may complete after revoke"
    );
}

#[tokio::test]
async fn revoke_closes_every_session_of_the_device_and_spares_others() {
    let h = start().await;
    let (phone_a, mut a1) = h.login("dev-a").await;
    let mut a2 = phone_a.connect_and_login(&h.url).await;
    let (_, mut b) = h.login("dev-b").await;
    assert_eq!(h.state.connected(), 3);

    assert!(h.state.revoke_device("dev-a").unwrap());
    a1.expect_closed().await;
    a2.expect_closed().await;
    b.send(&ClientMessage::Ping { t: 5 }).await;
    assert_eq!(b.recv().await, ServerMessage::Pong { t: 5 });
    eventually(|| h.state.connected() == 1).await;
    assert_eq!(h.state.connected_devices(), vec!["dev-b".to_owned()]);
    assert!(!h.state.revoke_device("dev-a").unwrap(), "already gone");
}

#[tokio::test]
async fn re_pairing_a_device_closes_its_old_sessions() {
    let h = start().await;
    let (_, mut old) = h.login("dev1").await;
    let secret = h.state.pairing().start(Instant::now());
    let mut ws = connect(&h.url).await;
    let mut new_phone = Phone::new("dev1");
    new_phone.pair(&mut ws, &secret).await;
    old.expect_closed().await;
    new_phone.connect_and_login(&h.url).await;
}

// -------------------------------------------------------------------- events

async fn next_event(rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>) -> AgentEvent {
    tokio::time::timeout(Duration::from_secs(1), rx.recv())
        .await
        .expect("no event within 1 s")
        .expect("event channel closed")
}

#[tokio::test]
async fn events_are_broadcast_for_pair_connect_disconnect_revoke() {
    let h = start().await;
    let mut rx = h.state.subscribe();
    let phone = h.pair_phone("dev1").await;
    assert_eq!(next_event(&mut rx).await, AgentEvent::Paired("dev1".into()));
    let session = phone.connect_and_login(&h.url).await;
    assert_eq!(
        next_event(&mut rx).await,
        AgentEvent::Connected("dev1".into())
    );
    drop(session);
    assert_eq!(
        next_event(&mut rx).await,
        AgentEvent::Disconnected("dev1".into())
    );
    assert!(h.state.revoke_device("dev1").unwrap());
    assert_eq!(
        next_event(&mut rx).await,
        AgentEvent::Revoked("dev1".into())
    );
}

#[tokio::test]
async fn sending_events_without_subscribers_is_harmless() {
    let h = start().await;
    let (_, session) = h.login("dev1").await; // nobody subscribed
    drop(session);
    eventually(|| h.state.connected() == 0).await;
}

// ------------------------------------------------------------------ transport

#[tokio::test]
async fn bind_reports_port_in_use() {
    let first = bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let addr = first.local_addr().unwrap();
    match bind(addr).await {
        Err(e @ BindError::InUse(port)) => {
            assert_eq!(port, addr.port());
            assert!(e.to_string().contains("already in use"));
        }
        other => panic!("expected InUse, got {other:?}"),
    }
}

#[tokio::test]
async fn non_lan_peer_gets_403_before_upgrade() {
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let h = start().await;
    let request = || {
        Request::builder()
            .uri("/ws")
            .header("connection", "upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .body(Body::empty())
            .unwrap()
    };
    let public: SocketAddr = "8.8.8.8:5555".parse().unwrap();
    let response = router(h.state.clone())
        .layer(MockConnectInfo(public))
        .oneshot(request())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // Without connection info we cannot tell who it is: refuse as well.
    let response = router(h.state.clone()).oneshot(request()).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let lan: SocketAddr = "192.168.1.9:5555".parse().unwrap();
    let response = router(h.state.clone())
        .layer(MockConnectInfo(lan))
        .oneshot(request())
        .await
        .unwrap();
    assert_ne!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_phone_app_is_offered_on_the_lan_only() {
    use axum::body::{Body, to_bytes};
    use axum::extract::connect_info::MockConnectInfo;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let h = start().await;
    let get = async |state: &AgentState, peer: &str| {
        router(state.clone())
            .layer(MockConnectInfo(peer.parse::<SocketAddr>().unwrap()))
            .oneshot(
                Request::builder()
                    .uri(APP_PATH)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    };
    let lan = "192.168.1.9:5555";
    assert!(!h.state.has_apk());
    assert_eq!(get(&h.state, lan).await.status(), StatusCode::NOT_FOUND);

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("app.apk");
    let state = h.state.clone().with_apk(Some(file.clone()));
    // Not built yet, then there.
    assert!(!state.has_apk());
    assert_eq!(get(&state, lan).await.status(), StatusCode::NOT_FOUND);
    std::fs::write(&file, b"PK-apk").unwrap();
    assert!(state.has_apk());
    let response = get(&state, lan).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["content-type"],
        "application/vnd.android.package-archive"
    );
    let disposition = response.headers()["content-disposition"].to_str().unwrap();
    assert!(disposition.contains("DeckStudio_") && disposition.contains(".apk"));
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(&body[..], b"PK-apk");

    let refused = get(&state, "8.8.8.8:5555").await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

// ---- Task 6: pushes -------------------------------------------------------------------

const QUIET: Duration = Duration::from_millis(150);

fn snap(t: u64) -> StatsSnapshot {
    StatsSnapshot {
        t,
        cpu: CpuStats {
            name: "cpu".into(),
            load_pct: Some(10.0),
            clock_mhz: None,
            temp_c: None,
            power_w: None,
            voltage_v: None,
            core_load_pct: vec![],
        },
        gpu: None,
        ram: RamStats {
            used_mb: 1,
            total_mb: 2,
        },
        disks: vec![],
        net: NetStats {
            down_bps: 0,
            up_bps: 0,
        },
    }
}

fn point(t: u64) -> StatsPoint {
    StatsPoint::from_snapshot(&snap(t))
}

fn weather(temp: f32) -> WeatherMessage {
    WeatherMessage {
        place: WeatherPlace {
            name: "Hanoi".into(),
            country: "VN".into(),
        },
        current: WeatherNow {
            temp_c: temp,
            code: 1,
            wind_kmh: 3.0,
            is_day: true,
        },
        daily: vec![WeatherDay {
            date: "2026-12-22".into(),
            code: 2,
            max_c: 20.0,
            min_c: 15.0,
        }],
        updated_at: 1,
    }
}

async fn recv_panel(s: &mut Session) -> PanelMessage {
    match s.recv().await {
        ServerMessage::Panel(panel) => panel,
        other => panic!("expected panel, got {other:?}"),
    }
}

fn page_ids(panel: &PanelMessage) -> Vec<&str> {
    panel.pages.iter().map(|p| p.id.as_str()).collect()
}

/// The stored panel plus a page made from the `music` template.
fn with_music_page(h: &Harness) -> PanelConfig {
    let mut panel = h.state.panel().get();
    panel
        .pages
        .push(page_from_template("music", &Default::default()).unwrap());
    panel
}

async fn subscribe(s: &mut Session, on: bool) {
    s.send(&ClientMessage::Subscribe {
        stats: on,
        procs: false,
    })
    .await;
}

#[tokio::test]
async fn panel_follows_slides_on_login() {
    let h = start().await;
    let todo = h
        .state
        .dashboard()
        .add_todo("Buy milk", "", None, None)
        .unwrap();
    h.state.publish_weather(weather(21.0));
    let phone = h.pair_phone("dev1").await;
    let mut s = phone.authenticate(connect(&h.url).await).await;
    let (welcome, layout) = s.read_welcome_and_layout().await;
    assert!(matches!(welcome, ServerMessage::Welcome { .. }));
    assert!(matches!(layout, ServerMessage::Layout(_)));
    assert_eq!(
        s.recv().await,
        ServerMessage::Slides {
            order: vec![SlideId::Details, SlideId::Deck, SlideId::Agenda]
        }
    );
    let panel = recv_panel(&mut s).await;
    assert_eq!(page_ids(&panel), ["home", "system", "deck", "planner"]);
    assert_eq!(panel, h.state.panel().get().to_message());
    assert_eq!(s.recv().await, ServerMessage::Weather(weather(21.0)));
    assert_eq!(s.recv().await, ServerMessage::Agenda { todos: vec![todo] });
    assert_eq!(
        s.recv().await,
        ServerMessage::Alerts(AlertSettings::default())
    );
    s.expect_silence(QUIET).await;
}

#[tokio::test]
async fn set_alerts_broadcasts_to_all_sessions() {
    let h = start().await;
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    let new = AlertSettings {
        lead_minutes: 60,
        battery_first: 30,
        battery_second: 15,
        ..AlertSettings::default()
    };
    h.state.dashboard().set_alerts(new.clone()).unwrap();
    for s in [&mut a, &mut b] {
        assert_eq!(s.recv().await, ServerMessage::Alerts(new.clone()));
    }
}

#[tokio::test]
async fn battery_emits_agent_event() {
    let h = start().await;
    let mut rx = h.state.subscribe();
    let (_p, mut s) = h.login("dev1").await;
    s.send(&ClientMessage::Battery {
        pct: 18,
        charging: false,
    })
    .await;
    let (device_id, pct, charging) = loop {
        if let AgentEvent::Battery {
            device_id,
            pct,
            charging,
        } = next_event(&mut rx).await
        {
            break (device_id, pct, charging);
        }
    };
    assert_eq!((device_id.as_str(), pct, charging), ("dev1", 18, false));
    s.expect_silence(QUIET).await;
}

#[tokio::test]
async fn battery_over_100_is_bad_message_and_keeps_session() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    s.send(&ClientMessage::Battery {
        pct: 101,
        charging: false,
    })
    .await;
    match s.recv().await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    s.send(&ClientMessage::Ping { t: 3 }).await;
    assert_eq!(s.recv().await, ServerMessage::Pong { t: 3 });
    assert_eq!(h.state.connected(), 1);
}

#[tokio::test]
async fn no_weather_until_published_then_pushed() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    s.expect_silence(QUIET).await;
    h.state.publish_weather(weather(5.0));
    assert_eq!(s.recv().await, ServerMessage::Weather(weather(5.0)));
}

#[tokio::test]
async fn clear_weather_reaches_live_sessions_and_new_ones_get_none() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    h.state.publish_weather(weather(5.0));
    assert_eq!(s.recv().await, ServerMessage::Weather(weather(5.0)));
    h.state.clear_weather();
    assert_eq!(s.recv().await, ServerMessage::WeatherClear {});
    assert!(h.state.latest_weather().is_none());
    // A phone that connects afterwards sees no weather at all.
    let (_q, mut t) = h.login("dev2").await;
    t.expect_silence(QUIET).await;
}

#[tokio::test]
async fn stats_only_to_subscribed_sessions() {
    let h = start().await;
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    assert_eq!(h.state.stats_subscribers(), 0);
    subscribe(&mut a, true).await;
    assert!(matches!(a.recv().await, ServerMessage::StatsHistory { .. }));
    assert_eq!(h.state.stats_subscribers(), 1);
    h.state.publish_stats(snap(7));
    assert_eq!(a.recv().await, ServerMessage::Stats(snap(7)));
    b.expect_silence(QUIET).await;
    // Unsubscribing stops them; dropping the session unregisters it.
    subscribe(&mut a, false).await;
    eventually(|| h.state.stats_subscribers() == 0).await;
    h.state.publish_stats(snap(8));
    a.expect_silence(QUIET).await;
    subscribe(&mut b, true).await;
    assert!(matches!(b.recv().await, ServerMessage::StatsHistory { .. }));
    assert_eq!(h.state.stats_subscribers(), 1);
    drop(b);
    eventually(|| h.state.stats_subscribers() == 0).await;
}

#[tokio::test]
async fn subscribe_sends_history_once() {
    let h = start().await;
    h.state.push_history(point(1));
    h.state.push_history(point(2));
    let (_p, mut s) = h.login("dev1").await;
    subscribe(&mut s, true).await;
    match s.recv().await {
        ServerMessage::StatsHistory {
            interval_ms,
            points,
        } => {
            assert_eq!(interval_ms, 5000);
            assert_eq!(points, vec![point(1), point(2)]);
        }
        other => panic!("expected statsHistory, got {other:?}"),
    }
    // Repeating the subscribe sends no second history.
    subscribe(&mut s, true).await;
    s.expect_silence(QUIET).await;
    // Off then on again is a new transition.
    subscribe(&mut s, false).await;
    subscribe(&mut s, true).await;
    assert!(matches!(s.recv().await, ServerMessage::StatsHistory { .. }));
}

#[tokio::test]
async fn todo_set_broadcasts_agenda_to_all_sessions() {
    let h = start().await;
    let todo = h
        .state
        .dashboard()
        .add_todo("Task", "", None, None)
        .unwrap();
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    a.send(&ClientMessage::TodoSet {
        id: todo.id.clone(),
        done: true,
    })
    .await;
    for s in [&mut a, &mut b] {
        match s.recv().await {
            ServerMessage::Agenda { todos } => {
                assert_eq!(todos.len(), 1);
                assert!(todos[0].done);
            }
            other => panic!("expected agenda, got {other:?}"),
        }
    }
    a.expect_silence(QUIET).await; // exactly one agenda for the sender
    assert!(h.state.dashboard().todos()[0].done);
}

#[tokio::test]
async fn todo_set_unknown_id_is_bad_message_and_keeps_session() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    s.send(&ClientMessage::TodoSet {
        id: "nope".into(),
        done: true,
    })
    .await;
    match s.recv().await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    // The phone ticked optimistically: the current agenda follows so it can revert.
    assert_eq!(s.recv().await, ServerMessage::Agenda { todos: vec![] });
    s.send(&ClientMessage::Ping { t: 9 }).await;
    assert_eq!(s.recv().await, ServerMessage::Pong { t: 9 });
    assert_eq!(h.state.connected(), 1);
}

#[tokio::test]
async fn slides_change_is_pushed() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    let mut slides = h.state.dashboard().slides();
    slides[1].enabled = false;
    let slides: Vec<SlideSetting> = slides;
    h.state.dashboard().set_slides(slides).unwrap();
    assert_eq!(
        s.recv().await,
        ServerMessage::Slides {
            order: vec![SlideId::Details, SlideId::Agenda]
        }
    );
}

#[tokio::test]
async fn saving_the_panel_pushes_it_to_live_sessions() {
    let h = start().await;
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    let mut panel = with_music_page(&h);
    panel.pages[1].enabled = false; // system
    let music = panel.pages[4].clone();
    h.state.panel().save(panel).unwrap();
    for s in [&mut a, &mut b] {
        let got = recv_panel(s).await;
        assert_eq!(page_ids(&got), ["home", "deck", "planner", "music"]);
        assert_eq!(got.pages[3].name, music.name);
        assert_eq!(got.pages[3].widgets, music.widgets);
        s.expect_silence(QUIET).await;
    }
}

#[tokio::test]
async fn a_session_that_missed_panel_events_gets_the_latest_panel_once() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    // No await between the saves: the session cannot run and its event queue overflows.
    let mut panel = h.state.panel().get();
    for n in 0..100 {
        panel.pages[0].name = format!("Home {n}");
        h.state.panel().save(panel.clone()).unwrap();
    }
    assert_eq!(recv_panel(&mut s).await.pages[0].name, "Home 99");
    s.expect_silence(QUIET).await;
}

#[tokio::test]
async fn slow_reader_does_not_block_stats() {
    let h = start_with(|s| s.with_idle_timeout(Duration::from_secs(30))).await;
    let (_slow_p, slow) = h.login("slow").await; // never reads again
    let (_p, mut fast) = h.login("fast").await;
    let mut slow = slow;
    subscribe(&mut slow, true).await;
    subscribe(&mut fast, true).await;
    assert!(matches!(
        fast.recv().await,
        ServerMessage::StatsHistory { .. }
    ));
    let started = Instant::now();
    for t in 0..5000 {
        h.state.publish_stats(snap(t));
        if t % 50 == 0 {
            // let the fast reader keep up
            tokio::task::yield_now().await;
        }
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "publish_stats blocked"
    );
    // The fast phone still gets the newest snapshot.
    let mut last = 0;
    while let Some(m) = fast.try_recv(QUIET).await {
        if let ServerMessage::Stats(s) = m {
            last = s.t;
        }
    }
    assert_eq!(last, 4999);
    drop(slow);
}

#[tokio::test]
async fn revoked_session_gets_no_pushes() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    subscribe(&mut s, true).await;
    assert!(matches!(s.recv().await, ServerMessage::StatsHistory { .. }));
    h.state.revoke_device("dev1").unwrap();
    h.state.publish_stats(snap(1));
    h.state.publish_weather(weather(1.0));
    s.expect_closed().await;
}

// ---- procs, media, mediaCmd ------------------------------------------------------------

fn procs(name: &str) -> ProcsMessage {
    let entry = ProcEntry {
        name: name.into(),
        cpu_pct: 12.5,
        mem_mb: 300,
    };
    ProcsMessage {
        by_cpu: vec![entry.clone()],
        by_mem: vec![entry],
    }
}

/// Paused, so it is sent exactly as it was published.
fn track(title: &str) -> MediaMessage {
    MediaMessage::Track(MediaTrack {
        app: "Player".into(),
        title: title.into(),
        artist: "Artist".into(),
        album: "Album".into(),
        playing: false,
        position_ms: 1_000,
        duration_ms: 200_000,
        at: 5,
        art: None,
    })
}

async fn subscribe_procs(s: &mut Session, on: bool) {
    s.send(&ClientMessage::Subscribe {
        stats: false,
        procs: on,
    })
    .await;
}

#[tokio::test]
async fn procs_go_only_to_procs_subscribers() {
    let h = start().await;
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    subscribe_procs(&mut a, true).await;
    eventually(|| h.state.procs_subscribers() == 1).await;
    assert_eq!(h.state.stats_subscribers(), 0);
    // No await between the two: only the newest one is kept.
    h.state.publish_procs(procs("old.exe"));
    h.state.publish_procs(procs("new.exe"));
    h.state.publish_stats(snap(1));
    assert_eq!(a.recv().await, ServerMessage::Procs(procs("new.exe")));
    a.expect_silence(QUIET).await;
    b.expect_silence(QUIET).await;
    subscribe_procs(&mut a, false).await;
    eventually(|| h.state.procs_subscribers() == 0).await;
    h.state.publish_procs(procs("late.exe"));
    a.expect_silence(QUIET).await;
}

#[tokio::test]
async fn subscribe_without_procs_field_means_false() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    let frame = s.c2s.seal(br#"{"type":"subscribe","stats":true}"#).unwrap();
    s.send_raw_binary(frame).await;
    assert!(matches!(s.recv().await, ServerMessage::StatsHistory { .. }));
    assert_eq!(h.state.stats_subscribers(), 1);
    assert_eq!(h.state.procs_subscribers(), 0);
}

#[tokio::test]
async fn media_reaches_every_session_and_new_logins() {
    let h = start().await;
    assert_eq!(h.state.latest_media(), None);
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    h.state.publish_media(track("Song"));
    assert_eq!(h.state.latest_media(), Some(track("Song")));
    for s in [&mut a, &mut b] {
        assert_eq!(s.recv().await, ServerMessage::Media(track("Song")));
        s.expect_silence(QUIET).await;
    }
    // A later login gets it once, between `panel` and `weather`.
    h.state.publish_weather(weather(9.0));
    let phone = h.pair_phone("dev3").await;
    let mut c = phone.authenticate(connect(&h.url).await).await;
    c.read_welcome_and_layout().await;
    assert!(matches!(c.recv().await, ServerMessage::Slides { .. }));
    recv_panel(&mut c).await;
    assert_eq!(c.recv().await, ServerMessage::Media(track("Song")));
    assert_eq!(c.recv().await, ServerMessage::Weather(weather(9.0)));
    assert!(matches!(c.recv().await, ServerMessage::Agenda { .. }));
    assert!(matches!(c.recv().await, ServerMessage::Alerts(_)));
    c.expect_silence(QUIET).await;
}

#[tokio::test]
async fn cleared_media_is_not_sent_to_new_logins_nor_announced() {
    let h = start().await;
    let (_a, mut a) = h.login("dev1").await;
    h.state.publish_media(track("Old"));
    assert_eq!(a.recv().await, ServerMessage::Media(track("Old")));
    h.state.clear_media();
    assert_eq!(h.state.latest_media(), None);
    a.expect_silence(QUIET).await;

    let phone = h.pair_phone("dev2").await;
    let mut b = phone.authenticate(connect(&h.url).await).await;
    b.read_welcome_and_layout().await;
    assert!(matches!(b.recv().await, ServerMessage::Slides { .. }));
    recv_panel(&mut b).await;
    assert!(matches!(b.recv().await, ServerMessage::Agenda { .. }));
}

#[tokio::test]
async fn a_playing_track_is_sent_with_its_position_now() {
    let read_at = wall_ms() - 60_000;
    let playing = MediaTrack {
        app: "Player".into(),
        title: "Song".into(),
        artist: String::new(),
        album: String::new(),
        playing: true,
        position_ms: 1_000,
        duration_ms: 200_000,
        at: read_at,
        art: None,
    };
    let h = start().await;
    let (_a, mut a) = h.login("dev1").await;
    h.state.publish_media(MediaMessage::Track(playing.clone()));
    let live = a.recv().await;
    // Logs in a minute into what the agent last read.
    let phone = h.pair_phone("dev2").await;
    let mut b = phone.authenticate(connect(&h.url).await).await;
    b.read_welcome_and_layout().await;
    assert!(matches!(b.recv().await, ServerMessage::Slides { .. }));
    recv_panel(&mut b).await;
    let at_login = b.recv().await;
    for got in [live, at_login] {
        let ServerMessage::Media(MediaMessage::Track(got)) = got else {
            panic!("expected a track, got {got:?}");
        };
        assert!((read_at + 60_000..=wall_ms()).contains(&got.at));
        assert_eq!(got.position_ms, 1_000 + (got.at - read_at));
        assert_eq!(got.title, "Song");
    }
    // What is cached stays as it was read.
    assert_eq!(h.state.latest_media(), Some(MediaMessage::Track(playing)));
}

fn wall_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    u64::try_from(since.unwrap().as_millis()).unwrap()
}

#[tokio::test]
async fn media_none_after_session_ends() {
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    h.state.publish_media(track("Song"));
    assert_eq!(s.recv().await, ServerMessage::Media(track("Song")));
    h.state.publish_media(MediaMessage::Nothing);
    let got = s.recv().await;
    assert_eq!(
        serde_json::to_value(&got).unwrap(),
        serde_json::json!({"type":"media","none":true})
    );
    s.expect_silence(QUIET).await;
}

#[tokio::test]
async fn media_cmd_presses_the_media_key() {
    use deckstudio_core::deck::MediaKey;
    let h = start().await;
    let (_p, mut s) = h.login("dev1").await;
    let mut pressed = Vec::new();
    for (cmd, key) in [
        (MediaCmd::PlayPause, MediaKey::PlayPause),
        (MediaCmd::Next, MediaKey::Next),
        (MediaCmd::Prev, MediaKey::Prev),
    ] {
        s.send(&ClientMessage::MediaCmd { cmd }).await;
        pressed.push(InputEvent::Media(key));
        eventually_long(|| h.backend.events() == pressed).await;
    }
    s.expect_silence(QUIET).await;
}

#[tokio::test]
async fn media_cmd_failure_is_reported_and_keeps_the_session() {
    let rig = Rig::new();
    let input: Arc<dyn InputBackend> = Arc::new(NoMedia(rig.backend.clone()));
    let h = start_rig(Arc::new(DeviceStore::in_memory()), rig, input, |s| s).await;
    let (_p, mut s) = h.login("dev1").await;
    s.send(&ClientMessage::MediaCmd {
        cmd: MediaCmd::Next,
    })
    .await;
    assert_eq!(
        expect_bad_message(&mut s).await,
        "Media keys are not supported on this computer"
    );
    sync(&mut s, 1).await;
}

#[tokio::test]
async fn media_wanted_needs_a_session_and_a_media_widget_or_an_open_preview() {
    let h = start().await;
    let with_media = with_music_page(&h);
    let mut without_media = with_media.clone();
    for page in &mut without_media.pages {
        page.widgets.retain(|w| w.kind.type_name() != "media");
    }
    h.state.panel().save(with_media.clone()).unwrap();
    assert!(!h.state.media_wanted(0), "a media page but no session");
    h.state.panel().save(without_media.clone()).unwrap();
    let (_p, s) = h.login("dev1").await;
    assert!(!h.state.media_wanted(0), "a session but no media page");
    h.state.panel().save(with_media).unwrap();
    assert!(h.state.media_wanted(0));
    drop(s);
    eventually(|| h.state.connected() == 0).await;
    assert!(!h.state.media_wanted(0));

    // The open page editor counts on its own, for 10 s after its last touch.
    h.state.panel().save(without_media).unwrap();
    let t = 1_000_000;
    assert!(!h.state.preview_active(t));
    h.state.touch_preview(t);
    assert!(h.state.preview_active(t + 9_999) && h.state.media_wanted(t + 9_999));
    assert!(!h.state.preview_active(t + 10_000) && !h.state.media_wanted(t + 10_000));
}

#[tokio::test]
async fn last_battery_remembers_the_newest_report() {
    let h = start().await;
    assert_eq!(h.state.last_battery(), None);
    let (_a, mut a) = h.login("dev1").await;
    let (_b, mut b) = h.login("dev2").await;
    let report = |pct, charging| ClientMessage::Battery { pct, charging };
    a.send(&report(80, false)).await;
    sync(&mut a, 1).await;
    assert_eq!(h.state.last_battery(), Some((80, false)));
    b.send(&report(35, true)).await;
    sync(&mut b, 2).await;
    assert_eq!(h.state.last_battery(), Some((35, true)));
    // A rejected report changes nothing.
    a.send(&report(101, false)).await;
    expect_bad_message(&mut a).await;
    assert_eq!(h.state.last_battery(), Some((35, true)));
}

#[tokio::test]
async fn preview_reads_back_stats_and_history() {
    let h = start().await;
    assert_eq!(h.state.latest_stats(), None);
    h.state.set_latest_stats(snap(1));
    h.state.set_latest_stats(snap(2));
    assert_eq!(h.state.latest_stats(), Some(snap(2)));
    h.state.push_history(point(1));
    h.state.push_history(point(2));
    assert_eq!(h.state.history_points(), vec![point(1), point(2)]);
}

// ------------------------------------------------------- deck-driven sessions

async fn start_sample(rig: Rig) -> Harness {
    let input: Arc<dyn InputBackend> = rig.backend.clone();
    start_rig(Arc::new(DeviceStore::in_memory()), rig, input, |s| s).await
}

fn press_on(page: &str, id: &str) -> ClientMessage {
    ClientMessage::Press {
        button_id: id.into(),
        page_id: Some(page.into()),
    }
}

fn release_on(page: &str, id: &str) -> ClientMessage {
    ClientMessage::Release {
        button_id: id.into(),
        page_id: Some(page.into()),
    }
}

/// Ping and wait for the pong; `state` pushes (the hub changed under an action) may
/// come in between.
async fn sync(session: &mut Session, t: u64) {
    session.send(&ClientMessage::Ping { t }).await;
    assert_eq!(
        recv_skipping_state(session).await,
        ServerMessage::Pong { t }
    );
}

async fn expect_layout(session: &mut Session) -> deckstudio_core::protocol::LayoutMessage {
    match session.recv().await {
        ServerMessage::Layout(l) => l,
        other => panic!("expected layout, got {other:?}"),
    }
}

async fn expect_bad_message(session: &mut Session) -> String {
    match recv_skipping_state(session).await {
        ServerMessage::Error { code, message } => {
            assert_eq!(code, ErrorCode::BadMessage);
            message
        }
        other => panic!("expected error, got {other:?}"),
    }
}

#[tokio::test]
async fn stale_page_press_is_ignored() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press_on("other", "ptt")).await;
    s.send(&release_on("other", "ptt")).await;
    sync(&mut s, 1).await;
    assert!(h.backend.events().is_empty());
    s.send(&press_on("main", "ptt")).await;
    sync(&mut s, 2).await;
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;
}

#[tokio::test]
async fn layout_change_releases_held_keys() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    // 1) A deck save while a hold button is down.
    s.send(&press_on("main", "ptt")).await;
    sync(&mut s, 1).await;
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;
    let mut deck = h.rig.deck.get();
    deck.pages[0].buttons[0].label = "Renamed".into();
    h.rig.deck.save(deck).unwrap();
    let layout = expect_layout(&mut s).await;
    assert_eq!(layout.buttons[0].label, "Renamed");
    // The key was released before the new layout went out.
    assert_eq!(h.backend.events(), ptt_down_up());
    // A late release for the old press is ignored (nothing held any more).
    s.send(&release_on("main", "ptt")).await;
    barrier(&mut s).await;
    assert_eq!(h.backend.events(), ptt_down_up());

    // 2) A page change while a hold button is down.
    s.send(&press_on("main", "ptt")).await;
    s.send(&press_on("main", "folder")).await;
    s.send(&release_on("main", "folder")).await;
    let layout = expect_layout(&mut s).await;
    assert_eq!(layout.page_id, "sub");
    assert_eq!(h.backend.events(), [ptt_down_up(), ptt_down_up()].concat());
    // And the press from the old page no longer runs on the new one.
    s.send(&release_on("main", "ptt")).await;
    barrier(&mut s).await;
    assert_eq!(h.backend.events().len(), 4);
}

#[tokio::test]
async fn deck_page_shows_the_page_of_a_slide() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    let to = |page: Option<&str>| ClientMessage::DeckPage {
        page_id: page.map(Into::into),
    };
    // A key held on the page that goes away is released before the new layout.
    s.send(&press_on("main", "ptt")).await;
    s.send(&to(Some("sub"))).await;
    let layout = expect_layout(&mut s).await;
    assert_eq!(
        (layout.root.as_deref(), layout.page_id.as_str()),
        (Some("sub"), "sub")
    );
    assert_eq!(h.backend.events(), ptt_down_up());
    // Its buttons work, and moving to another page keeps saying which slide it is for.
    s.send(&press_on("sub", "__back")).await;
    s.send(&release_on("sub", "__back")).await;
    let layout = expect_layout(&mut s).await;
    assert_eq!(
        (layout.root.as_deref(), layout.page_id.as_str()),
        (Some("sub"), "main")
    );
    // A page that does not exist shows home; no page means home.
    s.send(&to(Some("gone"))).await;
    let layout = expect_layout(&mut s).await;
    assert_eq!(
        (layout.root.as_deref(), layout.page_id.as_str()),
        (Some("gone"), "main")
    );
    s.send(&to(None)).await;
    let layout = expect_layout(&mut s).await;
    assert_eq!((layout.root, layout.page_id.as_str()), (None, "main"));
}

#[tokio::test]
async fn page_open_and_back_per_session() {
    let h = start_sample(Rig::new()).await;
    let (_, mut a) = h.login("dev-a").await;
    let (_, mut b) = h.login("dev-b").await;
    a.send(&press_on("main", "folder")).await;
    a.send(&release_on("main", "folder")).await;
    let layout = expect_layout(&mut a).await;
    assert_eq!(layout.page_id, "sub");
    assert_eq!(layout.buttons[0].id, "__back");
    assert_eq!(layout.buttons[0].slot, 0);
    // The other phone stays on `main` and its button still works.
    b.send(&press_on("main", "copy")).await;
    b.send(&release_on("main", "copy")).await;
    sync(&mut b, 1).await;
    eventually_long(|| h.backend.events().len() == 4).await;
    a.send(&press_on("sub", "__back")).await;
    a.send(&release_on("sub", "__back")).await;
    assert_eq!(expect_layout(&mut a).await.page_id, "main");
}

#[tokio::test]
async fn deleted_current_page_falls_back_home() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press_on("main", "folder")).await;
    s.send(&release_on("main", "folder")).await;
    assert_eq!(expect_layout(&mut s).await.page_id, "sub");
    let mut deck = h.rig.deck.get();
    deck.pages.retain(|p| p.id != "sub");
    deck.pages[0].buttons.retain(|b| b.id != "folder");
    h.rig.deck.save(deck).unwrap();
    let layout = expect_layout(&mut s).await;
    assert_eq!(layout.page_id, "main");
    // The session really is on `main` now.
    s.send(&press_on("main", "ptt")).await;
    sync(&mut s, 1).await;
    eventually_long(|| h.backend.events() == vec![InputEvent::Down(Key::F(13))]).await;
}

#[tokio::test]
async fn deck_save_pushes_layout_to_all_sessions() {
    let h = start_sample(Rig::new()).await;
    let (_, mut a) = h.login("dev-a").await;
    let (_, mut b) = h.login("dev-b").await;
    let mut deck = h.rig.deck.get();
    deck.pages[0].buttons[0].label = "Changed".into();
    h.rig.deck.save(deck).unwrap();
    for s in [&mut a, &mut b] {
        let l = expect_layout(s).await;
        assert_eq!(l.page_id, "main");
        assert_eq!(l.buttons[0].label, "Changed");
    }
}

#[tokio::test]
async fn launch_failure_is_reported() {
    let rig = Rig::with_launcher(deckstudio_core::launcher::RecordingLauncher::failing(
        "boom",
    ));
    let h = start_sample(rig).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("run")).await;
    s.send(&release("run")).await;
    // Generic text only: the launcher's detail never reaches the phone.
    assert_eq!(
        expect_bad_message(&mut s).await,
        "The action failed on the computer"
    );
    s.send(&press("web")).await;
    s.send(&release("web")).await;
    assert_eq!(
        expect_bad_message(&mut s).await,
        "The action failed on the computer"
    );
    sync(&mut s, 1).await; // the session survives
}

#[tokio::test]
async fn url_action_uses_launcher() {
    use deckstudio_core::launcher::LaunchCall;
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("web")).await;
    s.send(&release("web")).await;
    sync(&mut s, 1).await;
    eventually_long(|| {
        h.rig.launcher.calls() == vec![LaunchCall::Url("https://example.com/x".into())]
    })
    .await;
}

/// A backend like macOS's: keys work, media keys do not.
struct NoMedia(Arc<RecordingBackend>);

impl InputBackend for NoMedia {
    fn key_down(&self, key: Key) -> Result<(), InputError> {
        self.0.key_down(key)
    }
    fn key_up(&self, key: Key) -> Result<(), InputError> {
        self.0.key_up(key)
    }
    fn type_text(&self, text: &str) -> Result<(), InputError> {
        self.0.type_text(text)
    }
    fn media(&self, key: deckstudio_core::deck::MediaKey) -> Result<(), InputError> {
        Err(InputError::MediaUnsupported(key))
    }
}

#[tokio::test]
async fn media_unsupported_on_macos_is_logged() {
    let rig = Rig::new();
    let input: Arc<dyn InputBackend> = Arc::new(NoMedia(rig.backend.clone()));
    let h = start_rig(Arc::new(DeviceStore::in_memory()), rig, input, |s| s).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("vol")).await;
    s.send(&release("vol")).await;
    assert!(
        expect_bad_message(&mut s)
            .await
            .contains("not supported on this computer")
    );
    // Still alive and still typing keys.
    s.send(&press("copy")).await;
    s.send(&release("copy")).await;
    sync(&mut s, 1).await;
    eventually_long(|| h.backend.events().len() == 4).await;
}

#[tokio::test]
async fn media_key_reaches_the_backend() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("vol")).await;
    s.send(&release("vol")).await;
    sync(&mut s, 1).await;
    eventually_long(|| {
        h.backend.events() == vec![InputEvent::Media(deckstudio_core::deck::MediaKey::VolUp)]
    })
    .await;
}

#[tokio::test]
async fn sound_toggle_via_player() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("beep")).await;
    s.send(&release("beep")).await;
    sync(&mut s, 1).await;
    eventually_long(|| h.rig.out.started.load(Ordering::SeqCst) == 1).await;
    s.send(&press("beep")).await;
    s.send(&release("beep")).await;
    sync(&mut s, 2).await;
    eventually_long(|| {
        h.rig
            .out
            .states
            .lock()
            .unwrap()
            .first()
            .is_some_and(|st| st.stopped.load(Ordering::SeqCst))
    })
    .await;
    assert_eq!(h.rig.out.started.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn corrupt_sound_is_reported_and_session_survives() {
    let h = start_sample(Rig::new()).await;
    h.rig.out.fail.store(true, Ordering::SeqCst);
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("beep")).await;
    s.send(&release("beep")).await;
    assert!(expect_bad_message(&mut s).await == "Sound could not play");
    sync(&mut s, 1).await;
    assert_eq!(h.state.connected(), 1);
}

#[tokio::test]
async fn icon_get_returns_png() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    let name = h.state.icons().builtin_names().remove(0);
    let hash = h.state.icons().builtin_hash(&name).unwrap();
    s.send(&ClientMessage::IconGet { hash: hash.clone() }).await;
    match s.recv().await {
        ServerMessage::Icon { hash: got, png } => {
            assert_eq!(got, hash);
            let bytes = deckstudio_core::crypto::b64d(&png).expect("base64url");
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(Some(bytes), h.state.icons().get(&hash));
        }
        other => panic!("expected icon, got {other:?}"),
    }
}

#[tokio::test]
async fn unknown_icon_is_bad_message() {
    let h = start_sample(Rig::new()).await;
    let (_, mut s) = h.login("dev1").await;
    for hash in ["0123456789abcdef", "../../etc/passwd", ""] {
        s.send(&ClientMessage::IconGet { hash: hash.into() }).await;
        expect_bad_message(&mut s).await;
    }
    sync(&mut s, 1).await; // connection kept
}

// ------------------------------------------------ actions in flight (blocking pool)

async fn start_gated() -> (Harness, Arc<GatedBackend>) {
    let recording = Arc::new(RecordingBackend::default());
    let gated = Arc::new(GatedBackend::new(recording.clone()));
    let h = start_with_backend(
        Arc::new(DeviceStore::in_memory()),
        recording,
        gated.clone(),
        |s| s,
    )
    .await;
    (h, gated)
}

#[tokio::test]
async fn revoke_while_hold_press_is_in_flight_releases_the_key() {
    let (h, gated) = start_gated().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await; // key_down blocks in the gate
    eventually_long(|| gated.entered.load(Ordering::SeqCst)).await;
    assert!(h.state.revoke_device("dev1").unwrap());
    session.expect_closed().await;
    eventually_long(|| h.state.connected() == 0).await;
    gated.open(); // the press completes after the session is gone
    eventually_long(|| h.backend.events() == ptt_down_up()).await;
}

#[tokio::test]
async fn shutdown_while_hold_press_is_in_flight_releases_the_key() {
    let (h, gated) = start_gated().await;
    let (_, mut session) = h.login("dev1").await;
    session.send(&press("ptt")).await;
    eventually_long(|| gated.entered.load(Ordering::SeqCst)).await;
    h.state.shutdown();
    eventually_long(|| h.state.connected() == 0).await;
    gated.open();
    eventually_long(|| h.backend.events() == ptt_down_up()).await;
    session.expect_closed().await;
}

#[tokio::test]
async fn ping_is_answered_during_a_slow_action_and_order_is_kept() {
    let (h, gated) = start_gated().await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("ptt")).await;
    eventually_long(|| gated.entered.load(Ordering::SeqCst)).await;
    // Queued behind the blocked action, in this order.
    s.send(&release("ptt")).await;
    s.send(&press("copy")).await;
    s.send(&release("copy")).await;
    sync(&mut s, 1).await; // answered while the action is still blocked
    assert!(h.backend.events().is_empty());
    gated.open();
    eventually_long(|| h.backend.events().len() == 6).await;
    assert_eq!(
        h.backend.events(),
        vec![
            InputEvent::Down(Key::F(13)),
            InputEvent::Up(Key::F(13)),
            InputEvent::Down(Key::Ctrl),
            InputEvent::Down(Key::Char('c')),
            InputEvent::Up(Key::Char('c')),
            InputEvent::Up(Key::Ctrl),
        ]
    );
    sync(&mut s, 2).await;
}

#[tokio::test]
async fn input_queue_overflow_closes_the_session_and_releases_keys() {
    let (h, gated) = start_gated().await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("ptt")).await; // blocks in the gate
    eventually_long(|| gated.entered.load(Ordering::SeqCst)).await;
    // Just over the cap queues up behind the blocked action.
    for _ in 0..66 {
        s.send(&press("copy")).await;
    }
    s.expect_closed().await;
    gated.open();
    eventually_long(|| h.state.connected() == 0).await;
    eventually_long(|| {
        let ev = h.backend.events();
        ev.first() == Some(&InputEvent::Down(Key::F(13)))
            && ev.contains(&InputEvent::Up(Key::F(13)))
    })
    .await;
}

fn set_level(id: &str, value: u8) -> ClientMessage {
    ClientMessage::SetLevel {
        button_id: id.into(),
        page_id: None,
        value,
    }
}

fn deck_with(buttons: Vec<deckstudio_core::deck::ButtonDef>) -> deckstudio_core::deck::DeckConfig {
    support::rig::single_page_deck(3, buttons)
}

#[tokio::test]
async fn obs_error_reports_generic_text() {
    use deckstudio_core::deck::{ActionDef, ObsOp};
    let rig = Rig::with_deck(deck_with(vec![support::rig::button(
        "rec",
        0,
        deckstudio_core::protocol::ButtonMode::Tap,
        ActionDef::Obs {
            op: ObsOp::ToggleRecord,
            scene: None,
            source: None,
        },
    )]));
    rig.hub.update_obs(|o| o.connected = true);
    rig.obs.fail.store(true, Ordering::SeqCst);
    let h = start_sample(rig).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("rec")).await;
    s.send(&release("rec")).await;
    // Generic text only: the OBS detail never reaches the phone.
    assert_eq!(
        expect_bad_message(&mut s).await,
        "The action failed on the computer"
    );
    // The session is still usable.
    sync(&mut s, 1).await;
}

#[tokio::test]
async fn set_level_over_the_wire() {
    use deckstudio_core::deck::{ActionDef, SystemOp};
    let rig = Rig::with_deck(deck_with(vec![
        support::rig::button(
            "vol",
            0,
            deckstudio_core::protocol::ButtonMode::Slider,
            ActionDef::System {
                op: SystemOp::Volume,
            },
        ),
        support::rig::button(
            "mute",
            1,
            deckstudio_core::protocol::ButtonMode::Tap,
            ActionDef::System { op: SystemOp::Mute },
        ),
    ]));
    rig.hub.update_audio(deckstudio_core::live::AudioSnapshot {
        available: true,
        mic_available: true,
        volume: 50,
        muted: false,
        mic_muted: false,
    });
    let h = start_sample(rig).await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&set_level("vol", 30)).await;
    s.send(&set_level("vol", 255)).await;
    // Ordered with the rest of the input: the barrier answers after both were applied.
    barrier(&mut s).await;
    assert_eq!(h.rig.audio.last_set_volume(), Some(100));
    assert_eq!(h.rig.hub.snapshot().audio.volume, 100);
    // A slider message for a tap button is a bad message, not a closed session.
    s.send(&set_level("mute", 5)).await;
    assert_eq!(
        expect_bad_message(&mut s).await,
        "that button has no slider"
    );
    sync(&mut s, 2).await;
}

#[tokio::test]
async fn slider_drag_behind_a_slow_action_is_coalesced() {
    use deckstudio_core::deck::{ActionDef, SystemOp};
    use deckstudio_core::protocol::ButtonMode;
    let rig = Rig::with_deck(deck_with(vec![
        support::rig::button("ptt", 0, ButtonMode::Hold, support::rig::hotkey("f13")),
        support::rig::button(
            "vol",
            1,
            ButtonMode::Slider,
            ActionDef::System {
                op: SystemOp::Volume,
            },
        ),
    ]));
    rig.hub.update_audio(deckstudio_core::live::AudioSnapshot {
        available: true,
        mic_available: true,
        volume: 50,
        muted: false,
        mic_muted: false,
    });
    let gated = Arc::new(GatedBackend::new(rig.backend.clone()));
    let h = start_rig(
        Arc::new(DeviceStore::in_memory()),
        rig,
        gated.clone(),
        |s| s,
    )
    .await;
    let (_, mut s) = h.login("dev1").await;
    s.send(&press("ptt")).await; // blocks in the gate
    eventually_long(|| gated.entered.load(Ordering::SeqCst)).await;
    // Far more than the 64-message queue: coalesced into one, the session stays open.
    for v in 1..=100u8 {
        s.send(&set_level("vol", v)).await;
    }
    sync(&mut s, 1).await;
    assert_eq!(
        h.rig.audio.last_set_volume(),
        None,
        "nothing runs behind the gate"
    );
    gated.open();
    eventually_long(|| h.rig.audio.last_set_volume() == Some(100)).await;
    sync(&mut s, 2).await;
}

// ------------------------------------------------------------------ live state

mod live_state {
    use super::*;
    use deckstudio_core::deck::{ActionDef, DeckConfig, ObsOp, PageOp, SystemOp};
    use deckstudio_core::live::AudioSnapshot;
    use deckstudio_core::protocol::{ButtonMode, ButtonState};
    use support::rig::{button, goto, page};

    /// `main`: speaker mute, volume slider, a jump to `other`. `other`: a record button.
    fn live_deck(_: &str) -> DeckConfig {
        DeckConfig {
            version: 1,
            home: "main".into(),
            pages: vec![
                page(
                    "main",
                    None,
                    vec![
                        button(
                            "mute",
                            1,
                            ButtonMode::Tap,
                            ActionDef::System { op: SystemOp::Mute },
                        ),
                        button(
                            "vol",
                            2,
                            ButtonMode::Slider,
                            ActionDef::System {
                                op: SystemOp::Volume,
                            },
                        ),
                        button("go", 3, ButtonMode::Tap, goto(PageOp::Goto, Some("other"))),
                    ],
                ),
                page(
                    "other",
                    None,
                    vec![
                        button(
                            "rec",
                            1,
                            ButtonMode::Tap,
                            ActionDef::Obs {
                                op: ObsOp::ToggleRecord,
                                scene: None,
                                source: None,
                            },
                        ),
                        button("back", 2, ButtonMode::Tap, goto(PageOp::Goto, Some("main"))),
                    ],
                ),
            ],
        }
    }

    async fn start_live() -> Harness {
        let rig = Rig::build(
            None,
            Arc::new(deckstudio_core::launcher::RecordingLauncher::default()),
            live_deck,
        );
        let input = rig.backend.clone();
        start_rig(Arc::new(DeviceStore::in_memory()), rig, input, |s| s).await
    }

    fn audio(volume: u8, muted: bool) -> AudioSnapshot {
        AudioSnapshot {
            available: true,
            mic_available: true,
            volume,
            muted,
            mic_muted: false,
        }
    }

    async fn expect_state(session: &mut Session) -> Vec<ButtonState> {
        match session.recv().await {
            ServerMessage::State { buttons } => buttons,
            other => panic!("expected state, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn session_receives_state_when_hub_changes() {
        let h = start_live().await;
        let (_, mut session) = h.login("dev1").await;
        h.rig.hub.update_audio(audio(40, true));
        let buttons = expect_state(&mut session).await;
        let ids: Vec<&str> = buttons.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["mute", "vol"], "only buttons that changed");
        let mute = &buttons[0];
        assert!(mute.on && !mute.unavailable);
        assert_eq!(buttons[1].level, Some(40));
        session.expect_silence(Duration::from_millis(150)).await;
    }

    #[tokio::test]
    async fn no_state_for_buttons_on_other_pages() {
        let h = start_live().await;
        let (_, mut session) = h.login("dev1").await;
        // `rec` lives on `other`; the phone is on `main`.
        h.rig.hub.update_obs(|o| {
            o.connected = true;
            o.recording = true;
        });
        session.expect_silence(Duration::from_millis(200)).await;
        // Going there shows the live state in the layout itself, with no extra `state`.
        session.send(&press("go")).await;
        session.send(&release("go")).await;
        match session.recv().await {
            ServerMessage::Layout(l) => {
                assert_eq!(l.page_id, "other");
                let rec = l.buttons.iter().find(|b| b.id == "rec").unwrap();
                assert!(rec.on && !rec.unavailable);
            }
            other => panic!("expected layout, got {other:?}"),
        }
        session.expect_silence(Duration::from_millis(150)).await;
        // Now `rec` is on the current page.
        h.rig.hub.update_obs(|o| o.recording = false);
        let buttons = expect_state(&mut session).await;
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].id, "rec");
        assert!(!buttons[0].on);
    }

    #[tokio::test]
    async fn layout_after_save_reflects_live_state() {
        let h = start_live().await;
        let (_, mut session) = h.login("dev1").await;
        h.rig.hub.update_audio(audio(70, true));
        expect_state(&mut session).await;
        // Saving the deck re-sends the layout, built from the live state of that moment.
        h.rig.deck.save(h.rig.deck.get()).unwrap();
        match session.recv().await {
            ServerMessage::Layout(l) => {
                let mute = l.buttons.iter().find(|b| b.id == "mute").unwrap();
                assert!(mute.on);
                let vol = l.buttons.iter().find(|b| b.id == "vol").unwrap();
                assert_eq!(vol.level, Some(70));
            }
            other => panic!("expected layout, got {other:?}"),
        }
        // The layout already carried it: no state for what the session has shown.
        session.expect_silence(Duration::from_millis(150)).await;
    }

    #[tokio::test]
    async fn state_bursts_are_coalesced() {
        let h = start_live().await;
        let (_, mut session) = h.login("dev1").await;
        // 100 changes, 2 ms apart (~200 ms): at most one `state` per 50 ms may go out.
        let hub = h.rig.hub.clone();
        let burst = tokio::spawn(async move {
            let began = Instant::now();
            for v in 1..=100u8 {
                hub.update_audio(audio(v, false));
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            began.elapsed()
        });
        let mut states = Vec::new();
        let start = Instant::now();
        while let Some(m) = session.try_recv(Duration::from_millis(300)).await {
            match m {
                ServerMessage::State { buttons } => states.push((start.elapsed(), buttons)),
                other => panic!("unexpected {other:?}"),
            }
        }
        let burst_len = burst.await.unwrap();
        assert!(!states.is_empty());
        // A 2 ms sleep takes 2 ms on macOS/Linux but ~15 ms on Windows, so the burst lasts
        // 200 ms to 1.5 s: at most one state per 50 ms of burst, plus the first and the last.
        let bound = (burst_len.as_millis() / 50) as usize + 2;
        assert!(
            states.len() <= bound,
            "{} state messages for a {burst_len:?} burst (bound {bound})",
            states.len()
        );
        for w in states.windows(2) {
            assert!(
                w[1].0 - w[0].0 >= Duration::from_millis(40),
                "two states {:?} apart",
                w[1].0 - w[0].0
            );
        }
        // The last one carries the final value.
        let last = &states.last().unwrap().1;
        assert!(last.iter().any(|b| b.id == "vol" && b.level == Some(100)));
    }
}

/// Server-level behaviour of the new actions: timing of `confirm` holds, live `state`
/// pushes and the generic error for a failing command.
mod actions {
    use super::*;
    use deckstudio_core::deck::{ActionDef, BrightnessOp, Metric, PowerOp, command_hash};
    use deckstudio_core::dispatcher::Actions;
    use deckstudio_core::monitor::MonitorReadings;
    use deckstudio_core::protocol::ButtonMode;
    use deckstudio_core::runner::{BrightnessControl, ProcessRunner, RecordingPower};
    use deckstudio_core::timers::{SystemClock, Timers};
    use support::rig::{button, single_page_deck};

    /// A brightness control whose `step` blocks until opened: a slow action in flight.
    #[derive(Default)]
    struct Gated {
        entered: AtomicBool,
        open: AtomicBool,
    }

    impl BrightnessControl for Gated {
        fn step(&self, _: bool) -> Result<u8, String> {
            self.entered.store(true, Ordering::SeqCst);
            while !self.open.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(50)
        }
        fn probe(&self) -> bool {
            true
        }
    }

    fn helper() -> String {
        let name = format!("argv_echo{}", std::env::consts::EXE_SUFFIX);
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .map(|d| d.join("examples").join(&name))
            .find(|p| p.is_file())
            .expect("example `argv_echo` not built")
            .to_string_lossy()
            .into_owned()
    }

    struct A {
        h: Harness,
        power: Arc<RecordingPower>,
        gate: Arc<Gated>,
    }

    async fn start_actions(buttons: Vec<deckstudio_core::deck::ButtonDef>) -> A {
        let rig = Rig::with_deck(single_page_deck(5, buttons));
        let hub = rig.hub.clone();
        hub.set_brightness_available(true);
        let power = Arc::new(RecordingPower::default());
        let gate = Arc::new(Gated::default());
        let actions = Actions {
            runner: Arc::new(ProcessRunner::new(hub.clone())),
            power: power.clone(),
            brightness: gate.clone(),
            timers: Arc::new(Timers::new(
                Arc::new(SystemClock::new()),
                hub.clone(),
                Box::new(|_| {}),
            )),
        };
        let backend: Arc<dyn InputBackend> = rig.backend.clone();
        let h = start_rig(Arc::new(DeviceStore::in_memory()), rig, backend, |s| {
            s.with_actions(actions).unwrap()
        })
        .await;
        A { h, power, gate }
    }

    fn up() -> ActionDef {
        ActionDef::Brightness {
            op: BrightnessOp::Up,
        }
    }

    fn off() -> ActionDef {
        ActionDef::Power {
            op: PowerOp::Shutdown,
        }
    }

    #[tokio::test]
    async fn short_power_press_queued_behind_a_slow_action_does_not_run() {
        let a = start_actions(vec![
            button("up", 0, ButtonMode::Tap, up()),
            button("off", 1, ButtonMode::Confirm, off()),
        ])
        .await;
        let (_, mut session) = a.h.login("dev1").await;
        // A slow action holds the session...
        session.send(&press("up")).await;
        session.send(&release("up")).await;
        eventually_long(|| a.gate.entered.load(Ordering::SeqCst)).await;
        // ...a 300 ms tap of the power button queues up behind it...
        session.send(&press("off")).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        session.send(&release("off")).await;
        // ...and is only handled after 1.6 s of waiting.
        tokio::time::sleep(Duration::from_millis(1300)).await;
        a.gate.open.store(true, Ordering::SeqCst);
        barrier(&mut session).await; // ordered behind the queued input
        assert!(a.power.calls().is_empty(), "a 300 ms tap ran shutdown");
        // A real hold of 1.6 s does run.
        session.send(&press("off")).await;
        tokio::time::sleep(Duration::from_millis(2000)).await;
        session.send(&release("off")).await;
        barrier(&mut session).await;
        assert_eq!(a.power.calls(), vec![PowerOp::Shutdown]);
    }

    #[tokio::test]
    async fn monitor_and_timer_state_reach_the_session() {
        let a = start_actions(vec![
            button(
                "cpu",
                0,
                ButtonMode::Tap,
                ActionDef::Monitor {
                    metric: Metric::Cpu,
                },
            ),
            button("pomo", 1, ButtonMode::Tap, ActionDef::Timer { minutes: 1 }),
        ])
        .await;
        let (_, mut session) = a.h.login("dev1").await;
        a.h.rig.hub.update_monitor(Some(MonitorReadings {
            cpu_pct: Some(37),
            ..MonitorReadings::default()
        }));
        match session.recv().await {
            ServerMessage::State { buttons } => {
                assert_eq!(buttons.len(), 1);
                assert_eq!(buttons[0].id, "cpu");
                assert_eq!(buttons[0].label.as_deref(), Some("CPU 37%"));
            }
            other => panic!("expected state, got {other:?}"),
        }
        session.send(&press("pomo")).await;
        session.send(&release("pomo")).await;
        match session.recv().await {
            ServerMessage::State { buttons } => {
                assert_eq!(buttons[0].id, "pomo");
                assert!(buttons[0].on);
                assert_eq!(buttons[0].label.as_deref(), Some("01:00"));
            }
            other => panic!("expected state, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn failing_command_sends_the_generic_error_to_the_phone() {
        let prog = helper();
        let args = vec!["--exit".to_owned(), "3".to_owned()];
        let confirmed = Some(command_hash(&prog, &args, None));
        let a = start_actions(vec![button(
            "run",
            0,
            ButtonMode::Tap,
            ActionDef::Command {
                program: prog,
                args,
                cwd: None,
                confirmed,
            },
        )])
        .await;
        let (_, mut session) = a.h.login("dev1").await;
        session.send(&press("run")).await;
        session.send(&release("run")).await;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match session.try_recv(left).await {
                Some(ServerMessage::Error { message, .. }) => {
                    assert_eq!(message, "The action failed on the computer");
                    break;
                }
                Some(_) => {}
                None => panic!("no error reached the phone"),
            }
        }
    }

    #[tokio::test]
    async fn failing_command_is_not_reported_to_a_phone_on_another_page() {
        let a = start_actions(vec![button("x", 0, ButtonMode::Tap, up())]).await;
        let (_, mut session) = a.h.login("dev1").await;
        a.h.rig.hub.report_command_failure("not-on-this-page");
        session.expect_silence(Duration::from_millis(300)).await;
    }
}
