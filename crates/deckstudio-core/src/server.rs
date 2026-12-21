//! WebSocket server for protocol v1.
//!
//! The session logic ([`run_session`]) is transport-independent: it works on a
//! stream of [`Incoming`] frames and a sink of [`ServerMessage`]s, so other
//! transports (e.g. Bluetooth) can reuse it. The axum handler only adapts frames.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use axum::routing::get;
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use thiserror::Error;
use tokio::net::TcpListener;

use crate::dispatcher::{DeviceSession, DispatchError, Dispatcher};
use crate::input::InputBackend;
use crate::layout::Page;
use crate::protocol::{ClientMessage, ErrorCode, PROTOCOL_VERSION, ServerMessage};

const DEFAULT_HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Clients ping every 2 s, so 6 s means three missed pings.
const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(6);

/// Shared agent state: one clone per connection.
#[derive(Clone)]
pub struct AgentState {
    page: Arc<Page>,
    dispatcher: Arc<Dispatcher>,
    agent_name: String,
    agent_version: String,
    hello_timeout: Duration,
    idle_timeout: Duration,
    connected: Arc<AtomicUsize>,
}

impl AgentState {
    pub fn new(
        page: Arc<Page>,
        backend: Arc<dyn InputBackend>,
        agent_name: String,
        agent_version: String,
    ) -> Self {
        Self {
            dispatcher: Arc::new(Dispatcher::new(page.clone(), backend)),
            page,
            agent_name,
            agent_version,
            hello_timeout: DEFAULT_HELLO_TIMEOUT,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            connected: Arc::new(AtomicUsize::new(0)),
        }
    }

    #[must_use]
    pub fn with_hello_timeout(mut self, d: Duration) -> Self {
        self.hello_timeout = d;
        self
    }

    /// How long an established session may stay silent before it is closed
    /// (and its held keys released). Default 6 s. Only application-level messages
    /// (e.g. `{"type":"ping"}`) reset it; WebSocket control ping/pong frames do not.
    #[must_use]
    pub fn with_idle_timeout(mut self, d: Duration) -> Self {
        self.idle_timeout = d;
        self
    }

    /// Number of sessions that completed the handshake and are still open.
    pub fn connected(&self) -> usize {
        self.connected.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Error)]
pub enum BindError {
    #[error("Port {0} is already in use by another application")]
    InUse(u16),
    #[error(transparent)]
    Io(std::io::Error),
}

pub async fn bind(addr: SocketAddr) -> Result<TcpListener, BindError> {
    TcpListener::bind(addr).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            BindError::InUse(addr.port())
        } else {
            BindError::Io(e)
        }
    })
}

pub fn router(state: AgentState) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state)
}

pub async fn serve(listener: TcpListener, state: AgentState) -> std::io::Result<()> {
    axum::serve(listener, router(state)).await
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AgentState>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AgentState) {
    let (sink, stream) = socket.split();
    let incoming = stream.filter_map(|frame| {
        std::future::ready(match frame {
            Ok(Message::Text(t)) => Some(Incoming::Text(t.as_str().to_owned())),
            Ok(Message::Binary(_)) => Some(Incoming::Binary),
            Ok(Message::Close(_)) | Err(_) => Some(Incoming::Closed),
            // Transport-level ping/pong is handled by the library.
            Ok(Message::Ping(_) | Message::Pong(_)) => None,
        })
    });
    let outgoing = sink.with(|m: ServerMessage| {
        std::future::ready(match serde_json::to_string(&m) {
            Ok(text) => Ok(Message::text(text)),
            Err(e) => {
                // Cannot happen for our own types; returning Err from `sink.with` ends the session.
                tracing::error!("failed to serialize server message: {e}");
                Err(axum::Error::new(e))
            }
        })
    });
    futures_util::pin_mut!(incoming, outgoing);
    run_session(&state, incoming, outgoing).await;
}

/// A transport-neutral inbound frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Text(String),
    Binary,
    Closed,
}

/// Runs one device session to completion. Returns when the peer closes, the
/// handshake fails or times out, or the outgoing side breaks. Always releases
/// held keys on the way out.
pub async fn run_session<I, O>(state: &AgentState, mut incoming: I, mut outgoing: O)
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<ServerMessage> + Unpin,
{
    if handshake(state, &mut incoming, &mut outgoing).await {
        // Count before welcome goes out so a client that saw the layout sees itself counted.
        let mut active = ActiveSession::new(state);
        if greet(state, &mut outgoing).await {
            message_loop(state, &mut active.session, &mut incoming, &mut outgoing).await;
        }
    }
    let _ = outgoing.close().await;
}

/// Counts the session as connected and, on drop (normal exit, panic or the
/// future being dropped), releases every held key and uncounts it.
struct ActiveSession<'a> {
    state: &'a AgentState,
    session: DeviceSession,
}

impl<'a> ActiveSession<'a> {
    fn new(state: &'a AgentState) -> Self {
        state.connected.fetch_add(1, Ordering::SeqCst);
        Self {
            state,
            session: DeviceSession::default(),
        }
    }
}

impl Drop for ActiveSession<'_> {
    fn drop(&mut self) {
        self.state.dispatcher.release_all(&mut self.session);
        self.state.connected.fetch_sub(1, Ordering::SeqCst);
    }
}

fn error(code: ErrorCode, message: &str) -> ServerMessage {
    ServerMessage::Error {
        code,
        message: message.to_owned(),
    }
}

/// Returns true when the peer's first message is a valid hello.
async fn handshake<I, O>(state: &AgentState, incoming: &mut I, outgoing: &mut O) -> bool
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<ServerMessage> + Unpin,
{
    let first = tokio::time::timeout(state.hello_timeout, incoming.next()).await;
    let Ok(Some(Incoming::Text(text))) = first else {
        if let Ok(Some(Incoming::Binary)) = first {
            let _ = outgoing
                .send(error(ErrorCode::HelloRequired, "expected a hello message"))
                .await;
        }
        return false;
    };
    match serde_json::from_str::<ClientMessage>(&text) {
        Ok(ClientMessage::Hello { protocol, .. }) if protocol == PROTOCOL_VERSION => true,
        Ok(ClientMessage::Hello { protocol, .. }) => {
            let _ = outgoing
                .send(error(
                    ErrorCode::UnsupportedProtocol,
                    &format!("unsupported protocol {protocol}, expected {PROTOCOL_VERSION}"),
                ))
                .await;
            false
        }
        _ => {
            let _ = outgoing
                .send(error(ErrorCode::HelloRequired, "expected a hello message"))
                .await;
            false
        }
    }
}

async fn greet<O>(state: &AgentState, outgoing: &mut O) -> bool
where
    O: Sink<ServerMessage> + Unpin,
{
    outgoing
        .send(ServerMessage::Welcome {
            agent_name: state.agent_name.clone(),
            agent_version: state.agent_version.clone(),
            agent_id: String::new(), // placeholder; Task 5 fills it from DeviceStore
        })
        .await
        .is_ok()
        && outgoing
            .send(ServerMessage::Layout(state.page.to_message()))
            .await
            .is_ok()
}

async fn message_loop<I, O>(
    state: &AgentState,
    session: &mut DeviceSession,
    incoming: &mut I,
    outgoing: &mut O,
) where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<ServerMessage> + Unpin,
{
    // A silent peer (no FIN, e.g. Wi-Fi dropped) is treated as closed.
    while let Ok(Some(frame)) = tokio::time::timeout(state.idle_timeout, incoming.next()).await {
        let reply = match frame {
            Incoming::Closed => break,
            Incoming::Binary => Some(error(
                ErrorCode::BadMessage,
                "binary frames are not supported",
            )),
            Incoming::Text(text) => match serde_json::from_str::<ClientMessage>(&text) {
                Err(e) => Some(error(
                    ErrorCode::BadMessage,
                    &format!("invalid message: {e}"),
                )),
                Ok(msg) => handle_message(state, session, msg),
            },
        };
        if let Some(reply) = reply
            && outgoing.send(reply).await.is_err()
        {
            break;
        }
    }
}

fn handle_message(
    state: &AgentState,
    session: &mut DeviceSession,
    msg: ClientMessage,
) -> Option<ServerMessage> {
    let result = match msg {
        ClientMessage::Hello { .. } | ClientMessage::Pair { .. } | ClientMessage::Auth { .. } => {
            return Some(error(ErrorCode::BadMessage, "already greeted"));
        }
        ClientMessage::Ping { t } => return Some(ServerMessage::Pong { t }),
        ClientMessage::Press { button_id } => state.dispatcher.press(session, &button_id),
        ClientMessage::Release { button_id } => state.dispatcher.release(session, &button_id),
    };
    match result {
        Ok(()) => None,
        Err(DispatchError::UnknownButton(id)) => Some(error(
            ErrorCode::UnknownButton,
            &format!("unknown button `{id}`"),
        )),
        Err(DispatchError::Input(e)) => {
            tracing::warn!("input backend error: {e}");
            None
        }
    }
}
