//! Listening in a browser: the page at [`LISTEN_PATH`] and its WebSocket.
//!
//! Off unless the user turns it on. A browser proves itself with the secret of the link, which
//! sits behind the `#` and so never appears in an HTTP request. There is no TLS on the LAN:
//! the sound itself is not encrypted here (it is for phones).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::AgentState;
use crate::speaker::{End, JoinError, ListenerKind, Next, SpeakerHub, write_pcm};

/// The page a browser opens to listen.
pub const LISTEN_PATH: &str = "/listen";

const PAGE: &str = include_str!("listen.html");
const CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
                   connect-src 'self' ws:; media-src 'self' blob: mediastream:; img-src data:; \
                   base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Close codes the page understands.
pub(super) const CLOSE_DISCONNECTED: u16 = 4000;
pub(super) const CLOSE_BAD_KEY: u16 = 4401;
const CLOSE_FULL: u16 = 4429;

const MAX_MESSAGE: usize = 1024;
/// A browser that is still there answers every ping by itself.
const PING_EVERY: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
struct Greeting {
    k: String,
}

pub(super) async fn page(State(state): State<AgentState>) -> Response {
    if enabled(&state).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
        (header::CONTENT_SECURITY_POLICY, CSP),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    (headers, PAGE).into_response()
}

pub(super) async fn socket(
    ws: WebSocketUpgrade,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(state): State<AgentState>,
) -> Response {
    let Some(hub) = enabled(&state).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    ws.max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(move |socket| listen(socket, peer, state, hub))
}

fn enabled(state: &AgentState) -> Option<&Arc<SpeakerHub>> {
    state
        .speaker()
        .filter(|hub| hub.is_on() && hub.browser_key().is_some())
}

fn is_key(hub: &SpeakerHub, given: &str) -> bool {
    hub.browser_key()
        .is_some_and(|key| same_secret(&key, given))
}

/// Compares digests, so the time taken says nothing about the secret.
pub(super) fn same_secret(secret: &str, given: &str) -> bool {
    Sha256::digest(secret) == Sha256::digest(given)
}

/// The secret in a page's first message, if that comes in time.
pub(super) async fn read_key(ws: &mut WebSocket, limit: Duration) -> Option<String> {
    match tokio::time::timeout(limit, ws.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => {
            serde_json::from_str::<Greeting>(&text).ok().map(|g| g.k)
        }
        _ => None,
    }
}

async fn listen(mut ws: WebSocket, peer: SocketAddr, state: AgentState, hub: Arc<SpeakerHub>) {
    let key = read_key(&mut ws, state.hello_timeout).await;
    let Some(key) = key.filter(|k| is_key(&hub, k)) else {
        tracing::warn!(
            "a browser at {} came with a wrong listening link",
            peer.ip()
        );
        return close(&mut ws, CLOSE_BAD_KEY).await;
    };
    let joined = hub.join(ListenerKind::Browser {
        ip: peer.ip().to_canonical().to_string(),
    });
    let mut listener = match joined {
        Ok(listener) => listener,
        Err(JoinError::Full) => return close(&mut ws, CLOSE_FULL).await,
        Err(JoinError::Unsupported | JoinError::Closed | JoinError::Off | JoinError::SentAway) => {
            return;
        }
    };
    // Checked again after joining: a change of the link before that found nobody to end.
    if !is_key(&hub, &key) {
        return close(&mut ws, CLOSE_BAD_KEY).await;
    }
    let format = serde_json::json!({
        "sampleRate": deckstudio_audio::SAMPLE_RATE,
        "channels": deckstudio_audio::CHANNELS,
    });
    if !send(&state, &mut ws, Message::text(format.to_string())).await {
        return;
    }

    let mut ping = tokio::time::interval(PING_EVERY);
    let mut answered = true;
    loop {
        tokio::select! {
            biased;
            got = ws.recv() => match got {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => answered = true,
            },
            _ = ping.tick() => {
                if !std::mem::take(&mut answered)
                    || !send(&state, &mut ws, Message::Ping(Default::default())).await
                {
                    return;
                }
            }
            next = listener.next() => match next {
                Next::Frame(frame) => {
                    let mut pcm = Vec::new();
                    write_pcm(&frame, 100, &mut pcm);
                    if !send(&state, &mut ws, Message::binary(pcm)).await {
                        return;
                    }
                }
                Next::End(End::Asked) => return close(&mut ws, CLOSE_DISCONNECTED).await,
                // The link changed, or the agent quits; only the first is for good.
                Next::End(End::Dropped) => {
                    if !is_key(&hub, &key) {
                        close(&mut ws, CLOSE_BAD_KEY).await;
                    }
                    return;
                }
            },
        }
    }
}

async fn send(state: &AgentState, ws: &mut WebSocket, m: Message) -> bool {
    matches!(
        tokio::time::timeout(state.idle_timeout, ws.send(m)).await,
        Ok(Ok(()))
    )
}

pub(super) async fn close(ws: &mut WebSocket, code: u16) {
    let frame = CloseFrame {
        code,
        reason: "".into(),
    };
    // Read on until the browser has answered: dropping a socket with unread data resets it, and
    // the browser would see a lost connection instead of the reason.
    let goodbye = async {
        if ws.send(Message::Close(Some(frame))).await.is_ok() {
            while let Some(Ok(_)) = ws.recv().await {}
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), goodbye).await;
}
