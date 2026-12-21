use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use deckstudio_core::input::{InputEvent, RecordingBackend};
use deckstudio_core::keys::Key;
use deckstudio_core::layout::default_page;
use deckstudio_core::protocol::{
    ClientMessage, ErrorCode, PROTOCOL_VERSION, Screen, ServerMessage,
};
use deckstudio_core::server::{AgentState, BindError, bind, serve};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start() -> (String, Arc<RecordingBackend>, AgentState) {
    start_with(|s| s).await
}

async fn start_with(
    f: impl FnOnce(AgentState) -> AgentState,
) -> (String, Arc<RecordingBackend>, AgentState) {
    let backend = Arc::new(RecordingBackend::default());
    let state = AgentState::new(
        Arc::new(default_page()),
        backend.clone(),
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
    (format!("ws://{addr}/ws"), backend, state)
}

fn hello() -> ClientMessage {
    ClientMessage::Hello {
        protocol: PROTOCOL_VERSION,
        device_id: "dev1".into(),
        app_version: "1.0".into(),
        screen: Screen {
            width: 1080,
            height: 1920,
        },
        nonce_c: "sLGys7S1tre4ubq7vL2-vw".into(),
    }
}

async fn send(ws: &mut Ws, m: &ClientMessage) {
    ws.send(Message::text(serde_json::to_string(m).unwrap()))
        .await
        .unwrap();
}

async fn recv(ws: &mut Ws) -> ServerMessage {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(1), ws.next())
            .await
            .expect("timed out waiting for a frame")
            .expect("socket closed")
            .expect("ws error");
        if let Message::Text(t) = frame {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

async fn handshake(url: &str) -> Ws {
    let (mut ws, _) = connect_async(url).await.unwrap();
    send(&mut ws, &hello()).await;
    assert!(matches!(recv(&mut ws).await, ServerMessage::Welcome { .. }));
    assert!(matches!(recv(&mut ws).await, ServerMessage::Layout(_)));
    ws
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

/// Waits for the server to close the socket (close frame, error or EOF).
async fn expect_closed(ws: &mut Ws) {
    let wait = async {
        while let Some(Ok(frame)) = ws.next().await {
            if matches!(frame, Message::Close(_)) {
                break;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(1), wait)
        .await
        .expect("socket was not closed within 1 s");
}

#[tokio::test]
async fn hello_gets_welcome_then_layout() {
    let (url, _, _) = start().await;
    let (mut ws, _) = connect_async(&url).await.unwrap();
    send(&mut ws, &hello()).await;
    match recv(&mut ws).await {
        ServerMessage::Welcome { agent_name, .. } => assert_eq!(agent_name, "TEST-PC"),
        other => panic!("expected welcome, got {other:?}"),
    }
    match recv(&mut ws).await {
        ServerMessage::Layout(l) => {
            assert_eq!(l.page_id, "main");
            assert_eq!(l.buttons.len(), 6);
        }
        other => panic!("expected layout, got {other:?}"),
    }
}

#[tokio::test]
async fn press_release_types_chord() {
    let (url, backend, _) = start().await;
    let mut ws = handshake(&url).await;
    send(
        &mut ws,
        &ClientMessage::Press {
            button_id: "copy".into(),
        },
    )
    .await;
    send(
        &mut ws,
        &ClientMessage::Release {
            button_id: "copy".into(),
        },
    )
    .await;
    send(&mut ws, &ClientMessage::Ping { t: 1 }).await; // barrier: processed in order
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 1 });
    assert_eq!(
        backend.events(),
        vec![
            InputEvent::Down(Key::Ctrl),
            InputEvent::Down(Key::Char('c')),
            InputEvent::Up(Key::Char('c')),
            InputEvent::Up(Key::Ctrl),
        ]
    );
}

#[tokio::test]
async fn ping_echoes_t() {
    let (url, _, _) = start().await;
    let mut ws = handshake(&url).await;
    send(&mut ws, &ClientMessage::Ping { t: 42 }).await;
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 42 });
}

#[tokio::test]
async fn unknown_button_keeps_connection() {
    let (url, backend, _) = start().await;
    let mut ws = handshake(&url).await;
    send(
        &mut ws,
        &ClientMessage::Press {
            button_id: "abc".into(),
        },
    )
    .await;
    match recv(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::UnknownButton),
        other => panic!("expected error, got {other:?}"),
    }
    send(&mut ws, &ClientMessage::Ping { t: 7 }).await;
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 7 });
    assert!(backend.events().is_empty());
}

#[tokio::test]
async fn malformed_json_keeps_connection() {
    let (url, backend, _) = start().await;
    let mut ws = handshake(&url).await;
    ws.send(Message::text("not json")).await.unwrap();
    match recv(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    send(&mut ws, &ClientMessage::Ping { t: 3 }).await;
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 3 });
    assert!(backend.events().is_empty());
}

#[tokio::test]
async fn first_message_must_be_hello() {
    let (url, _, state) = start().await;
    let (mut ws, _) = connect_async(&url).await.unwrap();
    send(&mut ws, &ClientMessage::Ping { t: 1 }).await;
    match recv(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::HelloRequired),
        other => panic!("expected error, got {other:?}"),
    }
    expect_closed(&mut ws).await;
    assert_eq!(state.connected(), 0);
}

#[tokio::test]
async fn wrong_protocol_is_rejected() {
    let (url, _, state) = start().await;
    let (mut ws, _) = connect_async(&url).await.unwrap();
    let ClientMessage::Hello {
        device_id,
        app_version,
        screen,
        ..
    } = hello()
    else {
        unreachable!()
    };
    send(
        &mut ws,
        &ClientMessage::Hello {
            protocol: 99,
            device_id,
            app_version,
            screen,
            nonce_c: "sLGys7S1tre4ubq7vL2-vw".into(),
        },
    )
    .await;
    match recv(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::UnsupportedProtocol),
        other => panic!("expected error, got {other:?}"),
    }
    expect_closed(&mut ws).await;
    assert_eq!(state.connected(), 0);
}

#[tokio::test]
async fn silent_client_times_out() {
    let (url, _, state) = start().await;
    let (mut ws, _) = connect_async(&url).await.unwrap();
    expect_closed(&mut ws).await;
    assert_eq!(state.connected(), 0);
}

#[tokio::test]
async fn dropping_connection_releases_held_keys() {
    let (url, backend, _) = start().await;
    let mut ws = handshake(&url).await;
    send(
        &mut ws,
        &ClientMessage::Press {
            button_id: "ptt".into(),
        },
    )
    .await;
    send(&mut ws, &ClientMessage::Ping { t: 1 }).await;
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 1 });
    assert_eq!(backend.events(), vec![InputEvent::Down(Key::F(13))]);
    drop(ws);
    eventually(|| {
        backend.events() == vec![InputEvent::Down(Key::F(13)), InputEvent::Up(Key::F(13))]
    })
    .await;
}

#[tokio::test]
async fn connected_counts_sessions() {
    let (url, _, state) = start().await;
    assert_eq!(state.connected(), 0);
    let ws = handshake(&url).await;
    assert_eq!(state.connected(), 1);
    drop(ws);
    eventually(|| state.connected() == 0).await;
}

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
async fn binary_frame_is_bad_message_and_keeps_connection() {
    let (url, backend, _) = start().await;
    let mut ws = handshake(&url).await;
    ws.send(Message::binary(vec![1u8, 2, 3])).await.unwrap();
    match recv(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    send(&mut ws, &ClientMessage::Ping { t: 5 }).await;
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 5 });
    assert!(backend.events().is_empty());
}

#[tokio::test]
async fn second_hello_is_bad_message() {
    let (url, _, _) = start().await;
    let mut ws = handshake(&url).await;
    send(&mut ws, &hello()).await;
    match recv(&mut ws).await {
        ServerMessage::Error { code, .. } => assert_eq!(code, ErrorCode::BadMessage),
        other => panic!("expected error, got {other:?}"),
    }
    send(&mut ws, &ClientMessage::Ping { t: 6 }).await;
    assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t: 6 });
}

#[tokio::test]
async fn idle_session_is_closed_and_held_keys_released() {
    let (url, backend, state) =
        start_with(|s| s.with_idle_timeout(Duration::from_millis(200))).await;
    let mut ws = handshake(&url).await;
    send(
        &mut ws,
        &ClientMessage::Press {
            button_id: "ptt".into(),
        },
    )
    .await;
    // Stay silent (socket kept open): the agent must give up on its own.
    eventually(|| {
        backend.events() == vec![InputEvent::Down(Key::F(13)), InputEvent::Up(Key::F(13))]
            && state.connected() == 0
    })
    .await;
    expect_closed(&mut ws).await;
}

#[tokio::test]
async fn pinging_client_stays_connected_past_idle_timeout() {
    let (url, _, state) = start_with(|s| s.with_idle_timeout(Duration::from_millis(500))).await;
    let mut ws = handshake(&url).await;
    // 12 pings x 60 ms = 720 ms of traffic, well past the 500 ms idle timeout.
    for t in 0..12 {
        tokio::time::sleep(Duration::from_millis(60)).await;
        send(&mut ws, &ClientMessage::Ping { t }).await;
        assert_eq!(recv(&mut ws).await, ServerMessage::Pong { t });
    }
    assert_eq!(state.connected(), 1);
}
