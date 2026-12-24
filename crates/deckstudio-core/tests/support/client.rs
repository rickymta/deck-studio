//! Phone-side test client for protocol v2, built on `deckstudio_core::crypto`.
//! It can also send raw frames, for attack tests.
#![allow(dead_code)]

use std::time::Duration;

use deckstudio_core::crypto::{
    FrameCipher, Key32, Nonce16, Secret, auth_mac, b64d_array, b64e, derive_token, pair_proof,
    random_bytes, session_keys,
};
use deckstudio_core::protocol::{ClientMessage, PROTOCOL_VERSION, Screen, ServerMessage};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const WAIT: Duration = Duration::from_secs(1);

pub async fn connect(url: &str) -> Ws {
    connect_async(url).await.expect("connect").0
}

pub fn screen() -> Screen {
    Screen {
        width: 1080,
        height: 1920,
    }
}

pub fn pair_message(secret: &Secret, device_id: &str, name: &str) -> ClientMessage {
    let nonce: Nonce16 = random_bytes();
    ClientMessage::Pair {
        device_id: device_id.into(),
        device_name: name.into(),
        nonce: b64e(&nonce),
        proof: b64e(&pair_proof(secret, device_id, &nonce)),
    }
}

pub fn hello_message(device_id: &str, nonce_c: &Nonce16) -> ClientMessage {
    hello_with_protocol(PROTOCOL_VERSION, device_id, nonce_c)
}

pub fn hello_with_protocol(protocol: u32, device_id: &str, nonce_c: &Nonce16) -> ClientMessage {
    ClientMessage::Hello {
        protocol,
        device_id: device_id.into(),
        app_version: "1.0".into(),
        screen: screen(),
        nonce_c: b64e(nonce_c),
    }
}

/// Sends a plain (handshake-phase) JSON text frame.
pub async fn send_plain(ws: &mut Ws, m: &ClientMessage) {
    ws.send(Message::text(serde_json::to_string(m).unwrap()))
        .await
        .unwrap();
}

/// Receives the next plain text frame as a server message.
pub async fn recv_plain(ws: &mut Ws) -> ServerMessage {
    loop {
        match next_frame(ws).await {
            Message::Text(t) => return serde_json::from_str(&t).unwrap(),
            Message::Close(_) => panic!("socket closed while waiting for a text frame"),
            Message::Binary(_) => panic!("unexpected binary frame in handshake phase"),
            _ => {}
        }
    }
}

async fn next_frame(ws: &mut Ws) -> Message {
    tokio::time::timeout(WAIT, ws.next())
        .await
        .expect("timed out waiting for a frame")
        .expect("socket closed")
        .expect("ws error")
}

/// Waits for the server to close the socket; fails if it sends anything but a close
/// (or control frames) first.
pub async fn expect_closed(ws: &mut Ws) {
    let wait = async {
        while let Some(frame) = ws.next().await {
            match frame {
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(Message::Ping(_) | Message::Pong(_)) => {}
                Ok(other) => panic!("expected the socket to close, got {other:?}"),
            }
        }
    };
    tokio::time::timeout(WAIT, wait)
        .await
        .expect("socket was not closed within 1 s");
}

/// An authenticated, encrypted connection to the agent.
pub struct Session {
    pub ws: Ws,
    pub c2s: FrameCipher,
    pub s2c: FrameCipher,
}

impl Session {
    /// Encrypts and sends a message; returns the exact bytes put on the wire.
    pub async fn send(&mut self, m: &ClientMessage) -> Vec<u8> {
        let frame = self.c2s.seal(&serde_json::to_vec(m).unwrap()).unwrap();
        self.ws.send(Message::binary(frame.clone())).await.unwrap();
        frame
    }

    pub async fn send_raw_binary(&mut self, bytes: Vec<u8>) {
        self.ws.send(Message::binary(bytes)).await.unwrap();
    }

    pub async fn send_text(&mut self, text: &str) {
        self.ws.send(Message::text(text)).await.unwrap();
    }

    /// Receives and decrypts the next binary frame.
    pub async fn recv(&mut self) -> ServerMessage {
        loop {
            match next_frame(&mut self.ws).await {
                Message::Binary(b) => {
                    let plain = self.s2c.open(&b).expect("server frame failed to decrypt");
                    return serde_json::from_slice(&plain).unwrap();
                }
                Message::Text(t) => panic!("unexpected text frame in encrypted phase: {t}"),
                Message::Close(_) => panic!("socket closed while waiting for a frame"),
                _ => {}
            }
        }
    }

    /// Reads `welcome` and `layout`, as every successful handshake ends with them.
    pub async fn read_welcome_and_layout(&mut self) -> (ServerMessage, ServerMessage) {
        (self.recv().await, self.recv().await)
    }

    /// Reads what follows `layout` on a fresh session with no weather yet: `slides`, `panel`,
    /// `agenda`, `alerts`.
    pub async fn read_slides_panel_agenda_alerts(&mut self) -> [ServerMessage; 4] {
        [
            self.recv().await,
            self.recv().await,
            self.recv().await,
            self.recv().await,
        ]
    }

    /// Next message within `wait`, or `None` if nothing arrives (panics if the socket closes).
    pub async fn try_recv(&mut self, wait: Duration) -> Option<ServerMessage> {
        let frame = tokio::time::timeout(wait, self.ws.next()).await.ok()?;
        match frame.expect("socket closed").expect("ws error") {
            Message::Binary(b) => {
                let plain = self.s2c.open(&b).expect("server frame failed to decrypt");
                Some(serde_json::from_slice(&plain).unwrap())
            }
            other => panic!("unexpected frame: {other:?}"),
        }
    }

    /// Asserts nothing is pushed within `wait`.
    pub async fn expect_silence(&mut self, wait: Duration) {
        if let Some(m) = self.try_recv(wait).await {
            panic!("expected silence, got {m:?}");
        }
    }

    pub async fn expect_closed(&mut self) {
        expect_closed(&mut self.ws).await;
    }
}

/// A phone: a device id and, once paired, its token.
pub struct Phone {
    pub device_id: String,
    pub token: Option<Key32>,
}

impl Phone {
    pub fn new(device_id: &str) -> Self {
        Self {
            device_id: device_id.into(),
            token: None,
        }
    }

    /// Runs `pair` on an open socket; on `paired` stores the token and returns the agentId.
    pub async fn pair(&mut self, ws: &mut Ws, secret: &Secret) -> String {
        send_plain(ws, &pair_message(secret, &self.device_id, "Test Phone")).await;
        match recv_plain(ws).await {
            ServerMessage::Paired { agent_id } => {
                self.token = Some(derive_token(secret, &self.device_id));
                agent_id
            }
            other => panic!("expected paired, got {other:?}"),
        }
    }

    /// `hello` → `challenge` → `auth` on an open socket (after `paired`, or fresh).
    /// Returns the session; `welcome`/`layout` are still unread.
    pub async fn authenticate(&self, mut ws: Ws) -> Session {
        let token = self.token.expect("phone is not paired");
        let nonce_c: Nonce16 = random_bytes();
        send_plain(&mut ws, &hello_message(&self.device_id, &nonce_c)).await;
        let nonce_s = match recv_plain(&mut ws).await {
            ServerMessage::Challenge { nonce_s } => b64d_array::<16>(&nonce_s).unwrap(),
            other => panic!("expected challenge, got {other:?}"),
        };
        send_plain(
            &mut ws,
            &ClientMessage::Auth {
                mac: b64e(&auth_mac(&token, &nonce_c, &nonce_s)),
            },
        )
        .await;
        let keys = session_keys(&token, &nonce_c, &nonce_s);
        Session {
            ws,
            c2s: FrameCipher::new(keys.c2s),
            s2c: FrameCipher::new(keys.s2c),
        }
    }

    /// Fresh connection for an already-paired phone, through to `welcome` + `layout`.
    pub async fn connect_and_login(&self, url: &str) -> Session {
        let mut session = self.authenticate(connect(url).await).await;
        let (welcome, layout) = session.read_welcome_and_layout().await;
        assert!(
            matches!(welcome, ServerMessage::Welcome { .. }),
            "{welcome:?}"
        );
        assert!(matches!(layout, ServerMessage::Layout(_)), "{layout:?}");
        let [slides, panel, agenda, alerts] = session.read_slides_panel_agenda_alerts().await;
        assert!(matches!(slides, ServerMessage::Slides { .. }), "{slides:?}");
        assert!(matches!(panel, ServerMessage::Panel(_)), "{panel:?}");
        assert!(matches!(agenda, ServerMessage::Agenda { .. }), "{agenda:?}");
        assert!(matches!(alerts, ServerMessage::Alerts(_)), "{alerts:?}");
        session
    }
}
