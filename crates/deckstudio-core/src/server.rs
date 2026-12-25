//! WebSocket server for protocol v2.
//!
//! The session logic ([`run_session`]) is transport-independent: it works on a
//! stream of [`Incoming`] frames and a sink of [`Outgoing`] frames, so other
//! transports (e.g. Bluetooth) can reuse it. The axum handler only adapts frames.
//!
//! Wire phases (see `protocol/PROTOCOL.md`): the handshake (`pair`/`hello`/`challenge`/`auth`)
//! uses plain JSON text frames; from `welcome` on every message is an AES-256-GCM binary
//! frame. In the encrypted phase anything unexpected closes the session silently.

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::rejection::ExtensionRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{self, ConnectInfo, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::serve::ListenerExt;
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use deckstudio_audio::AudioControl;
use deckstudio_sound::{SoundPlayer, SoundStore};

use crate::crypto::{
    FrameCipher, Key32, SessionKeys, b64d, b64d_array, b64e, random_bytes, session_keys,
    verify_auth_mac,
};
use crate::dashboard::DashboardStore;
use crate::deck_store::DeckStore;
use crate::devices::{DeviceStore, PairedDevice, StoreError};
use crate::dispatcher::{DeviceSession, Dispatcher, Launcher, ObsControl};
use crate::history::History;
use crate::icon_store::IconStore;
use crate::input::InputBackend;
use crate::live::LiveHub;
use crate::netfilter::is_lan_peer;
use crate::pairing::PairingManager;
use crate::panel_store::PanelStore;
use crate::plugins::{self, BUILT_IN, Plugins};
use crate::protocol::{
    ClientMessage, ErrorCode, MediaMessage, PROTOCOL_VERSION, ServerMessage, StatsSnapshot,
    WeatherMessage,
};
use crate::push::Mailbox;
use crate::speaker::SpeakerHub;

mod audio;
mod listen;
mod plugin;
mod publish;
mod session;
mod tab;

pub use audio::run_audio_session;
pub use listen::LISTEN_PATH;
pub use plugin::run_plugin_session;
pub use tab::TAB_PATH;

const DEFAULT_HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Clients ping every 2 s, so 6 s means three missed pings.
const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(6);
/// Largest WebSocket message accepted from a peer; real messages are far smaller.
const MAX_INCOMING_BYTES: usize = 16 * 1024;
/// The same for `/plugin/<id>`: one picture of a camera, with room to spare.
const MAX_PLUGIN_BYTES: usize = 2 * 1024 * 1024;
const MAX_DEVICE_ID_LEN: usize = 128;
const EVENT_CAPACITY: usize = 64;

/// Things the desktop UI wants to know about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentEvent {
    Paired(String),
    Connected(String),
    Disconnected(String),
    Revoked(String),
    /// A phone reported its battery level.
    Battery {
        device_id: String,
        pct: u8,
        charging: bool,
    },
}

/// One live session: the token that revokes it and its mailbox for server pushes.
struct SessionEntry {
    cancel: CancellationToken,
    mailbox: Arc<Mailbox>,
}

/// Live sessions per device.
#[derive(Default)]
struct Registry {
    next_id: u64,
    by_device: HashMap<String, HashMap<u64, SessionEntry>>,
}

/// Shared agent state: one clone per connection.
#[derive(Clone)]
pub struct AgentState {
    deck: Arc<DeckStore>,
    icons: Arc<IconStore>,
    dispatcher: Arc<Dispatcher>,
    hub: Arc<LiveHub>,
    devices: Arc<DeviceStore>,
    pairing: Arc<PairingManager>,
    dashboard: Arc<DashboardStore>,
    panel: Arc<PanelStore>,
    history: Arc<Mutex<History>>,
    weather: Arc<Mutex<Option<WeatherMessage>>>,
    media: Arc<Mutex<Option<MediaMessage>>>,
    latest_stats: Arc<Mutex<Option<StatsSnapshot>>>,
    /// Newest battery report of any phone: (pct, charging).
    battery: Arc<Mutex<Option<(u8, bool)>>>,
    /// When (ms) the desktop page editor last called `touch_preview`.
    preview_touched: Arc<Mutex<Option<u64>>>,
    agent_name: String,
    agent_version: String,
    /// The Android app offered at [`APP_PATH`].
    apk: Option<Arc<Path>>,
    /// Sends the computer's sound to phones and browsers.
    speaker: Option<Arc<SpeakerHub>>,
    /// Without them everything built in is on and phones hear nothing about plugins.
    plugins: Option<Arc<Plugins>>,
    hello_timeout: Duration,
    idle_timeout: Duration,
    connected: Arc<AtomicUsize>,
    shutting_down: Arc<AtomicBool>,
    sessions: Arc<Mutex<Registry>>,
    events: broadcast::Sender<AgentEvent>,
}

impl AgentState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        deck: Arc<DeckStore>,
        icons: Arc<IconStore>,
        backend: Arc<dyn InputBackend>,
        launcher: Arc<dyn Launcher>,
        sounds: Arc<SoundPlayer>,
        sound_store: Arc<SoundStore>,
        hub: Arc<LiveHub>,
        obs: Arc<dyn ObsControl>,
        audio: Arc<dyn AudioControl>,
        devices: Arc<DeviceStore>,
        pairing: Arc<PairingManager>,
        dashboard: Arc<DashboardStore>,
        panel: Arc<PanelStore>,
        agent_name: String,
        agent_version: String,
    ) -> Self {
        Self {
            dispatcher: Arc::new(Dispatcher::new(
                deck.clone(),
                backend,
                launcher,
                sounds,
                sound_store,
                obs,
                audio,
                hub.clone(),
            )),
            hub,
            deck,
            icons,
            devices,
            pairing,
            dashboard,
            panel,
            history: Arc::new(Mutex::new(History::new())),
            weather: Arc::new(Mutex::new(None)),
            media: Arc::new(Mutex::new(None)),
            latest_stats: Arc::new(Mutex::new(None)),
            battery: Arc::new(Mutex::new(None)),
            preview_touched: Arc::new(Mutex::new(None)),
            agent_name,
            agent_version,
            apk: None,
            speaker: None,
            plugins: None,
            hello_timeout: DEFAULT_HELLO_TIMEOUT,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            connected: Arc::new(AtomicUsize::new(0)),
            shutting_down: Arc::new(AtomicBool::new(false)),
            sessions: Arc::new(Mutex::new(Registry::default())),
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    /// Wires the real `command`, `power`, `brightness` and `timer` effects in. Call right
    /// after [`AgentState::new`], before the state is cloned.
    ///
    /// # Errors
    /// The state was already cloned, so the dispatcher can no longer be changed.
    pub fn with_actions(mut self, actions: crate::dispatcher::Actions) -> Result<Self, String> {
        let d = Arc::get_mut(&mut self.dispatcher)
            .ok_or("with_actions called after the state was cloned")?;
        d.install(actions);
        Ok(self)
    }

    /// Offers the Android app in this file at [`APP_PATH`]. The file may appear later.
    #[must_use]
    pub fn with_apk(mut self, apk: Option<PathBuf>) -> Self {
        self.apk = apk.map(Into::into);
        self
    }

    /// Whether a phone can download the app from this agent right now.
    pub fn has_apk(&self) -> bool {
        self.apk.as_ref().is_some_and(|p| p.is_file())
    }

    /// Lets phones and browsers listen to this computer.
    #[must_use]
    pub fn with_speaker(mut self, hub: Arc<SpeakerHub>) -> Self {
        self.speaker = Some(hub);
        self
    }

    pub fn speaker(&self) -> Option<&Arc<SpeakerHub>> {
        self.speaker.as_ref()
    }

    /// Lets the user turn parts off, and phones talk to the plugins. After [`Self::with_speaker`].
    #[must_use]
    pub fn with_plugins(mut self, plugins: Arc<Plugins>) -> Self {
        let sessions = self.sessions.clone();
        plugins.on_tell(move |plugin, device_id, data| {
            let registry = sessions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for session in registry.by_device.get(device_id).into_iter().flatten() {
                session.1.mailbox.post_plugin_message(plugin, data.clone());
            }
        });
        self.plugins = Some(plugins);
        self.apply_plugins();
        self
    }

    pub fn plugins(&self) -> Option<&Arc<Plugins>> {
        self.plugins.as_ref()
    }

    /// Whether this plugin does its work.
    pub fn plugin_on(&self, id: &str) -> bool {
        self.plugins.as_ref().is_none_or(|p| p.is_on(id))
    }

    /// [`Plugins::enable`], and what follows from it for phones (blocking).
    ///
    /// # Errors
    /// A sentence for the user.
    pub fn enable_plugin(&self, id: &str, on: bool) -> Result<(), String> {
        let plugins = self.plugins.as_ref().ok_or("There are no plugins")?;
        let result = plugins.enable(id, on);
        self.apply_plugins();
        result
    }

    /// Takes away from phones what belongs to a plugin that is off, or gives it back.
    fn apply_plugins(&self) {
        let off = BUILT_IN.into_iter().filter(|id| !self.plugin_on(id));
        let off: BTreeSet<&'static str> = off.collect();
        self.deck.set_off(&off);
        self.panel.set_off(&off);
        if let Some(hub) = self.speaker() {
            hub.set_on(!off.contains(plugins::PHONE_AUDIO));
        }
    }

    /// How long each handshake step may wait for the phone's message. Default 5 s.
    #[must_use]
    pub fn with_hello_timeout(mut self, d: Duration) -> Self {
        self.hello_timeout = d;
        self
    }

    /// How long an established session may stay silent before it is closed
    /// (and its held keys released). Default 6 s. Only application-level messages
    /// (e.g. an encrypted `ping`) reset it; WebSocket control ping/pong frames do not.
    #[must_use]
    pub fn with_idle_timeout(mut self, d: Duration) -> Self {
        self.idle_timeout = d;
        self
    }

    /// Number of sessions that completed the handshake and are still open.
    pub fn connected(&self) -> usize {
        self.connected.load(Ordering::SeqCst)
    }

    /// The name phones are told in `welcome`.
    pub fn agent_name(&self) -> &str {
        &self.agent_name
    }

    pub fn devices(&self) -> &Arc<DeviceStore> {
        &self.devices
    }

    pub fn pairing(&self) -> &Arc<PairingManager> {
        &self.pairing
    }

    pub fn dashboard(&self) -> &Arc<DashboardStore> {
        &self.dashboard
    }

    pub fn panel(&self) -> &Arc<PanelStore> {
        &self.panel
    }

    pub fn hub(&self) -> &Arc<LiveHub> {
        &self.hub
    }

    pub fn deck(&self) -> &Arc<DeckStore> {
        &self.deck
    }

    pub fn icons(&self) -> &Arc<IconStore> {
        &self.icons
    }

    /// Ids of devices that currently have at least one live session (sorted).
    pub fn connected_devices(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .registry()
            .by_device
            .iter()
            .filter(|(_, sessions)| !sessions.is_empty())
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Asks a connected phone to turn its speaker on; false when it is not connected. Whether it
    /// did shows in [`SpeakerHub::listeners`].
    pub fn start_speaker(&self, device_id: &str) -> bool {
        if let Some(hub) = self.speaker() {
            hub.told_to_stay_away(device_id); // no longer
        }
        let reg = self.registry();
        let Some(sessions) = reg.by_device.get(device_id) else {
            return false;
        };
        for session in sessions.values() {
            session.mailbox.post_speaker_start();
        }
        !sessions.is_empty()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.events.subscribe()
    }

    /// Removes the device from the store and closes every live session of it (their held
    /// keys are released as the sessions unwind). Returns whether the device existed.
    /// If the store cannot be written nothing is closed and the device stays paired.
    pub fn revoke_device(&self, device_id: &str) -> Result<bool, StoreError> {
        let removed = self.devices.remove(device_id)?;
        self.cancel_sessions(device_id);
        if removed {
            if let Some(Err(e)) = self.speaker().map(|hub| hub.forget_volume(device_id)) {
                tracing::warn!("cannot forget the volume of {device_id}: {e}");
            }
            self.emit(AgentEvent::Revoked(device_id.to_owned()));
        }
        Ok(removed)
    }

    /// Starts an orderly stop: refuses new sessions and cancels every live one, so each
    /// session task unwinds and releases the keys it holds. Returns immediately; watch
    /// [`connected`](Self::connected) reach 0 to know the sessions are gone.
    pub fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        if let Some(hub) = self.speaker() {
            hub.shutdown();
        }
        let tokens: Vec<CancellationToken> = self
            .registry()
            .by_device
            .values()
            .flat_map(|m| m.values().map(|e| e.cancel.clone()))
            .collect();
        for token in tokens {
            token.cancel();
        }
    }

    /// Whether [`shutdown`](Self::shutdown) has been called; background tasks stop on it.
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    fn emit(&self, event: AgentEvent) {
        // No receivers is fine: the UI may not be listening.
        let _ = self.events.send(event);
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn cancel_sessions(&self, device_id: &str) {
        if let Some(hub) = self.speaker() {
            hub.drop_device(device_id);
        }
        if let Some(plugins) = &self.plugins {
            plugins.drop_device(device_id);
        }
        let tokens: Vec<CancellationToken> = self
            .registry()
            .by_device
            .get(device_id)
            .map(|m| m.values().map(|e| e.cancel.clone()).collect())
            .unwrap_or_default();
        for token in tokens {
            token.cancel();
        }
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

/// Where a phone's browser downloads the Android app.
pub const APP_PATH: &str = "/app";

pub fn router(state: AgentState) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .route("/audio", get(audio_handler))
        .route("/plugin/{id}", get(plugin_handler))
        .route(LISTEN_PATH, get(listen::page))
        .route("/listen/ws", get(listen::socket))
        .route(TAB_PATH, get(tab::page))
        .route("/tab/ws", get(tab::socket))
        .route(APP_PATH, get(app_handler))
        .layer(middleware::from_fn(lan_only))
        .with_state(state)
}

/// Serves on `listener`. Peers outside the LAN are refused (use this, not a bare
/// `axum::serve(router(..))`, so the peer address is known).
pub async fn serve(listener: TcpListener, state: AgentState) -> std::io::Result<()> {
    // Small frames go out at once: sound (and a button's echo) must not wait for more.
    let listener = listener.tap_io(|stream| {
        if let Err(e) = stream.set_nodelay(true) {
            tracing::debug!("cannot set TCP_NODELAY: {e}");
        }
    });
    axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
}

/// Answers 403 before any WebSocket upgrade unless the peer is on the LAN (or loopback).
/// Fails closed when the peer address is unknown.
async fn lan_only(
    peer: Result<ConnectInfo<SocketAddr>, ExtensionRejection>,
    request: Request,
    next: Next,
) -> Response {
    match peer {
        Ok(ConnectInfo(addr)) if is_lan_peer(addr.ip()) => next.run(request).await,
        Ok(ConnectInfo(addr)) => {
            tracing::warn!("refused connection from non-LAN peer {addr}");
            StatusCode::FORBIDDEN.into_response()
        }
        Err(_) => {
            tracing::warn!("refused connection: peer address unknown");
            StatusCode::FORBIDDEN.into_response()
        }
    }
}

/// The Android app as a download. It is the same public file for everyone and holds no
/// secret, so it needs no pairing; [`lan_only`] still applies.
async fn app_handler(State(state): State<AgentState>) -> Response {
    let Some(path) = state.apk.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(apk)) => {
            let name = format!(
                "attachment; filename=\"DeckStudio_{}.apk\"",
                state.agent_version
            );
            let headers = [
                (
                    header::CONTENT_TYPE,
                    "application/vnd.android.package-archive".to_owned(),
                ),
                (header::CONTENT_DISPOSITION, name),
                (header::CACHE_CONTROL, "no-store".to_owned()),
            ];
            (headers, apk).into_response()
        }
        Ok(Err(e)) => {
            tracing::warn!("cannot read the phone app: {e}");
            StatusCode::NOT_FOUND.into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AgentState>) -> Response {
    ws.max_message_size(MAX_INCOMING_BYTES)
        .max_frame_size(MAX_INCOMING_BYTES)
        .on_upgrade(move |socket| async move {
            let (incoming, outgoing) = frames(socket);
            futures_util::pin_mut!(incoming, outgoing);
            run_session(&state, incoming, outgoing).await;
        })
}

async fn audio_handler(ws: WebSocketUpgrade, State(state): State<AgentState>) -> Response {
    ws.max_message_size(MAX_INCOMING_BYTES)
        .max_frame_size(MAX_INCOMING_BYTES)
        .on_upgrade(move |socket| async move {
            let (incoming, outgoing) = frames(socket);
            futures_util::pin_mut!(incoming, outgoing);
            run_audio_session(&state, incoming, outgoing).await;
        })
}

async fn plugin_handler(
    ws: WebSocketUpgrade,
    extract::Path(id): extract::Path<String>,
    State(state): State<AgentState>,
) -> Response {
    ws.max_message_size(MAX_PLUGIN_BYTES)
        .max_frame_size(MAX_PLUGIN_BYTES)
        .on_upgrade(move |socket| async move {
            let (incoming, outgoing) = frames(socket);
            futures_util::pin_mut!(incoming, outgoing);
            run_plugin_session(&state, &id, incoming, outgoing).await;
        })
}

/// The socket as the transport-neutral frames the sessions work on.
fn frames(
    socket: WebSocket,
) -> (
    impl Stream<Item = Incoming>,
    impl Sink<Outgoing, Error = axum::Error>,
) {
    let (sink, stream) = socket.split();
    let incoming = stream.filter_map(|frame| {
        std::future::ready(match frame {
            Ok(Message::Text(t)) => Some(Incoming::Text(t.as_str().to_owned())),
            Ok(Message::Binary(b)) => Some(Incoming::Binary(b.to_vec())),
            Ok(Message::Close(_)) | Err(_) => Some(Incoming::Closed),
            // Transport-level ping/pong is handled by the library.
            Ok(Message::Ping(_) | Message::Pong(_)) => None,
        })
    });
    let outgoing = sink.with(|m: Outgoing| {
        std::future::ready(Ok::<_, axum::Error>(match m {
            Outgoing::Text(t) => Message::text(t),
            Outgoing::Binary(b) => Message::binary(b),
        }))
    });
    (incoming, outgoing)
}

/// A transport-neutral inbound frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Text(String),
    Binary(Vec<u8>),
    Closed,
}

/// A transport-neutral outbound frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outgoing {
    Text(String),
    Binary(Vec<u8>),
}

/// Runs one device session to completion. Returns when the peer closes, the
/// handshake fails or times out, the device is revoked, or the outgoing side breaks.
/// Always releases held keys on the way out.
pub async fn run_session<I, O>(state: &AgentState, mut incoming: I, mut outgoing: O)
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    if let Some(auth) = handshake(state, true, &mut incoming, &mut outgoing).await {
        encrypted_phase(state, auth, &mut incoming, &mut outgoing).await;
    }
    let _ = outgoing.close().await;
}

fn error(code: ErrorCode, message: &str) -> ServerMessage {
    ServerMessage::Error {
        code,
        message: message.to_owned(),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Sends one frame, giving up after `limit` (a peer that stops reading must not pin us).
async fn send_out<O>(outgoing: &mut O, frame: Outgoing, limit: Duration) -> bool
where
    O: Sink<Outgoing> + Unpin,
{
    matches!(
        tokio::time::timeout(limit, outgoing.send(frame)).await,
        Ok(Ok(()))
    )
}

/// Handshake-phase send: plain JSON text.
async fn send_plain<O>(state: &AgentState, outgoing: &mut O, msg: &ServerMessage) -> bool
where
    O: Sink<Outgoing> + Unpin,
{
    match serde_json::to_string(msg) {
        Ok(text) => send_out(outgoing, Outgoing::Text(text), state.hello_timeout).await,
        Err(e) => {
            tracing::error!("failed to serialize server message: {e}");
            false
        }
    }
}

async fn reject<O>(state: &AgentState, outgoing: &mut O, code: ErrorCode, message: &str)
where
    O: Sink<Outgoing> + Unpin,
{
    let _ = send_plain(state, outgoing, &error(code, message)).await;
}

/// Encrypted-phase send. Failing to seal our own message is an internal error: it is logged
/// and the session ends; the peer is never told it was at fault.
async fn send_encrypted<O>(
    state: &AgentState,
    cipher: &mut FrameCipher,
    outgoing: &mut O,
    msg: &ServerMessage,
) -> bool
where
    O: Sink<Outgoing> + Unpin,
{
    let plain = match serde_json::to_vec(msg) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("failed to serialize server message: {e}");
            return false;
        }
    };
    send_sealed(state, cipher, outgoing, &plain).await
}

/// Encrypts and sends `plain` as it is.
async fn send_sealed<O>(
    state: &AgentState,
    cipher: &mut FrameCipher,
    outgoing: &mut O,
    plain: &[u8],
) -> bool
where
    O: Sink<Outgoing> + Unpin,
{
    let frame = match cipher.seal(plain) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!("failed to encrypt outgoing frame, closing session: {e}");
            return false;
        }
    };
    send_out(outgoing, Outgoing::Binary(frame), state.idle_timeout).await
}

/// What the phone sent at a handshake step.
enum Step {
    Msg(ClientMessage),
    /// Malformed JSON or a binary frame.
    Invalid,
    /// Closed, stream ended or the step timed out: just hang up.
    End,
}

async fn next_step<I>(state: &AgentState, incoming: &mut I) -> Step
where
    I: Stream<Item = Incoming> + Unpin,
{
    match tokio::time::timeout(state.hello_timeout, incoming.next()).await {
        Ok(Some(Incoming::Text(text))) => {
            serde_json::from_str(&text).map_or(Step::Invalid, Step::Msg)
        }
        Ok(Some(Incoming::Binary(_))) => Step::Invalid,
        Ok(Some(Incoming::Closed) | None) | Err(_) => Step::End,
    }
}

struct Authenticated {
    device_id: String,
    token: Key32,
    keys: SessionKeys,
}

struct Hello {
    protocol: u32,
    device_id: String,
    nonce_c: String,
}

/// `pair` (where `pairing` allows it) or `hello` → `challenge` → `auth`. `Some` only when the phone
/// proved it holds the token.
async fn handshake<I, O>(
    state: &AgentState,
    pairing: bool,
    incoming: &mut I,
    outgoing: &mut O,
) -> Option<Authenticated>
where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    // Step 1: `pair` (then `hello`) or `hello`.
    let first = match next_step(state, incoming).await {
        Step::End => return None,
        Step::Msg(ClientMessage::Pair {
            device_id,
            device_name,
            nonce,
            proof,
        }) if pairing => {
            if !pair(state, outgoing, &device_id, &device_name, &nonce, &proof).await {
                return None;
            }
            next_step(state, incoming).await
        }
        other => other,
    };
    let hello = match first {
        Step::End => return None,
        Step::Msg(ClientMessage::Hello {
            protocol,
            device_id,
            nonce_c,
            ..
        }) => Hello {
            protocol,
            device_id,
            nonce_c,
        },
        _ => {
            reject(
                state,
                outgoing,
                ErrorCode::HelloRequired,
                "expected a hello message",
            )
            .await;
            return None;
        }
    };

    // Step 2: validate the hello.
    if hello.protocol != PROTOCOL_VERSION {
        reject(
            state,
            outgoing,
            ErrorCode::UnsupportedProtocol,
            &format!(
                "unsupported protocol {}, expected {PROTOCOL_VERSION}",
                hello.protocol
            ),
        )
        .await;
        return None;
    }
    let Some(device) = state.devices.get(&hello.device_id) else {
        reject(
            state,
            outgoing,
            ErrorCode::UnknownDevice,
            "this device is not paired",
        )
        .await;
        return None;
    };
    let Some(nonce_c) = b64d_array::<16>(&hello.nonce_c) else {
        reject(
            state,
            outgoing,
            ErrorCode::BadMessage,
            "nonceC must be 16 bytes of base64url",
        )
        .await;
        return None;
    };
    let nonce_s = random_bytes::<16>();
    if !send_plain(
        state,
        outgoing,
        &ServerMessage::Challenge {
            nonce_s: b64e(&nonce_s),
        },
    )
    .await
    {
        return None;
    }

    // Step 3: `auth`. Anything but a correct `auth` is an authentication failure.
    let mac = match next_step(state, incoming).await {
        Step::End => return None,
        Step::Msg(ClientMessage::Auth { mac }) => b64d(&mac),
        _ => None,
    };
    let valid = mac.is_some_and(|mac| verify_auth_mac(&device.token, &nonce_c, &nonce_s, &mac));
    if !valid {
        reject(
            state,
            outgoing,
            ErrorCode::AuthFailed,
            "authentication failed",
        )
        .await;
        return None;
    }
    Some(Authenticated {
        device_id: device.device_id,
        keys: session_keys(&device.token, &nonce_c, &nonce_s),
        token: device.token,
    })
}

/// Handles a `pair` message; on success the device is stored and `paired` has been sent.
async fn pair<O>(
    state: &AgentState,
    outgoing: &mut O,
    device_id: &str,
    device_name: &str,
    nonce: &str,
    proof: &str,
) -> bool
where
    O: Sink<Outgoing> + Unpin,
{
    let (Some(nonce), Some(proof)) = (b64d_array::<16>(nonce), b64d(proof)) else {
        tracing::info!("pairing refused: malformed nonce or proof");
        reject(state, outgoing, ErrorCode::PairingFailed, "pairing failed").await;
        return false;
    };
    if device_id.is_empty() || device_id.len() > MAX_DEVICE_ID_LEN {
        tracing::info!("pairing refused: invalid device id");
        reject(state, outgoing, ErrorCode::PairingFailed, "pairing failed").await;
        return false;
    }
    let token = match state
        .pairing
        .complete(device_id, &nonce, &proof, Instant::now())
    {
        Ok(token) => token,
        Err(e) => {
            tracing::info!("pairing refused: {e}");
            reject(state, outgoing, ErrorCode::PairingFailed, "pairing failed").await;
            return false;
        }
    };
    let device = PairedDevice {
        device_id: device_id.to_owned(),
        name: device_name.to_owned(),
        token,
        paired_at: now_ms(),
        last_seen: None,
    };
    if let Err(e) = state.devices.upsert(device) {
        tracing::error!("cannot store paired device: {e}");
        reject(state, outgoing, ErrorCode::PairingFailed, "pairing failed").await;
        return false;
    }
    // The old token is gone: sessions that were using it must not outlive the re-pairing.
    state.cancel_sessions(device_id);
    state.emit(AgentEvent::Paired(device_id.to_owned()));
    send_plain(
        state,
        outgoing,
        &ServerMessage::Paired {
            agent_id: state.devices.agent_id(),
        },
    )
    .await
}

/// A registered, counted session. On drop (normal exit, revoke, panic or the future being
/// dropped) it releases every held key, unregisters itself and announces the disconnect.
struct ActiveSession<'a> {
    state: &'a AgentState,
    device_id: String,
    id: u64,
    cancel: CancellationToken,
    mailbox: Arc<Mailbox>,
    session: DeviceSession,
}

impl<'a> ActiveSession<'a> {
    /// Registers the session so it can be revoked, then re-checks that the device is still
    /// paired with the same token (a revoke or re-pair may have happened mid-handshake).
    fn register(state: &'a AgentState, device_id: &str, token: &Key32) -> Option<Self> {
        let cancel = CancellationToken::new();
        let mailbox = Arc::new(Mailbox::default());
        let id = {
            let mut reg = state.registry();
            reg.next_id += 1;
            let id = reg.next_id;
            reg.by_device
                .entry(device_id.to_owned())
                .or_default()
                .insert(
                    id,
                    SessionEntry {
                        cancel: cancel.clone(),
                        mailbox: mailbox.clone(),
                    },
                );
            id
        };
        // A shutdown that started before the insert above would have missed this token.
        if state.shutting_down.load(Ordering::SeqCst)
            || !state
                .devices
                .get(device_id)
                .is_some_and(|d| d.token == *token)
        {
            unregister(state, device_id, id);
            return None;
        }
        // Count before welcome goes out so a client that saw the layout sees itself counted.
        state.connected.fetch_add(1, Ordering::SeqCst);
        state.emit(AgentEvent::Connected(device_id.to_owned()));
        Some(Self {
            state,
            device_id: device_id.to_owned(),
            id,
            cancel,
            mailbox,
            session: DeviceSession::new(&state.deck.get().home),
        })
    }
}

fn unregister(state: &AgentState, device_id: &str, id: u64) {
    let mut reg = state.registry();
    if let Some(sessions) = reg.by_device.get_mut(device_id) {
        sessions.remove(&id);
        if sessions.is_empty() {
            reg.by_device.remove(device_id);
        }
    }
}

impl Drop for ActiveSession<'_> {
    fn drop(&mut self) {
        self.state.dispatcher.release_all(&mut self.session);
        unregister(self.state, &self.device_id, self.id);
        self.state.connected.fetch_sub(1, Ordering::SeqCst);
        self.state
            .emit(AgentEvent::Disconnected(self.device_id.clone()));
    }
}

async fn encrypted_phase<I, O>(
    state: &AgentState,
    auth: Authenticated,
    incoming: &mut I,
    outgoing: &mut O,
) where
    I: Stream<Item = Incoming> + Unpin,
    O: Sink<Outgoing> + Unpin,
{
    let Some(mut active) = ActiveSession::register(state, &auth.device_id, &auth.token) else {
        tracing::info!("device {} was revoked during the handshake", auth.device_id);
        return;
    };
    if let Err(e) = state.devices.touch(&auth.device_id, now_ms()) {
        tracing::warn!("cannot record last-seen time: {e}");
    }
    let cancel = active.cancel.clone();
    let mailbox = active.mailbox.clone();
    let mut channel = Channel {
        rx: FrameCipher::new(auth.keys.c2s),
        tx: FrameCipher::new(auth.keys.s2c),
    };
    // `biased`: a revoked session must never be polled first and dispatch buffered input.
    tokio::select! {
        biased;
        () = cancel.cancelled() => {
            tracing::info!("device {} revoked; closing its session", auth.device_id);
        }
        () = session::session_loop(state, &cancel, &mailbox, &auth.device_id, &mut active.session, &mut channel, incoming, outgoing) => {}
    }
    // `active` drops here: keys released, session unregistered.
}

struct Channel {
    /// Phone → agent.
    rx: FrameCipher,
    /// Agent → phone.
    tx: FrameCipher,
}
