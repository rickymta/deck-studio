//! One browser tab as the sound of the phones: the page at [`TAB_PATH`], opened on this computer,
//! lets the user pick a tab and sends its sound back over a WebSocket.
//!
//! Only this computer may use it, and only with the secret of the link: any website open in the
//! browser can reach `localhost`, and none of them may play sound on the phones.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::AgentState;
use super::listen::{CLOSE_BAD_KEY, CLOSE_DISCONNECTED, close, read_key, same_secret};
use crate::speaker::{Pushed, SpeakerHub};

/// The page that sends a tab.
pub const TAB_PATH: &str = "/tab";

const PAGE: &str = include_str!("tab.html");
const CSP: &str = "default-src 'none'; script-src 'unsafe-inline' blob:; \
                   style-src 'unsafe-inline'; connect-src 'self' ws:; img-src data:; \
                   base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Another page took over.
const CLOSE_REPLACED: u16 = 4409;

/// The page sends 10 ms at a time (1920 bytes).
const MAX_MESSAGE: usize = 16 * 1024;
/// Bytes of one sample of both channels.
const SAMPLE_BYTES: usize = 4;

pub(super) async fn page(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(state): State<AgentState>,
) -> Response {
    if hub(&state, peer).is_none() {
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
    let Some(hub) = hub(&state, peer).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    ws.max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(move |socket| receive(socket, state, hub))
}

fn hub(state: &AgentState, peer: SocketAddr) -> Option<&Arc<SpeakerHub>> {
    state
        .speaker()
        .filter(|hub| hub.is_on() && peer.ip().to_canonical().is_loopback())
}

async fn receive(mut ws: WebSocket, state: AgentState, hub: Arc<SpeakerHub>) {
    let key = read_key(&mut ws, state.hello_timeout).await;
    if !key.is_some_and(|k| same_secret(hub.tab_key(), &k)) {
        tracing::warn!("a page without the right link tried to send a browser tab");
        return close(&mut ws, CLOSE_BAD_KEY).await;
    }
    let mut feed = hub.share_tab();
    // Checked after sharing: turning it off before that found no tab to stop.
    if !hub.is_on() {
        return close(&mut ws, CLOSE_DISCONNECTED).await;
    }
    let mut samples = Vec::new();
    let mut told = None;
    loop {
        // The page says when nobody hears it. It sends all the time, so this is seen soon.
        let listening = hub.anyone_listening();
        if told != Some(listening) {
            told = Some(listening);
            let status = format!(r#"{{"listening":{listening}}}"#);
            if ws.send(Message::text(status)).await.is_err() {
                return;
            }
        }
        let Some(Ok(message)) = ws.recv().await else {
            return;
        };
        let Message::Binary(bytes) = message else {
            continue;
        };
        if bytes.len() % SAMPLE_BYTES != 0 {
            tracing::warn!("a tab sent half a sample; ignoring it");
            continue;
        }
        samples.clear();
        samples.extend(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b)),
        );
        match feed.push(&samples) {
            Pushed::Sent => {}
            Pushed::Stopped => return close(&mut ws, CLOSE_DISCONNECTED).await,
            Pushed::Replaced => return close(&mut ws, CLOSE_REPLACED).await,
        }
    }
}
