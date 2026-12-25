//! obs-websocket v5 client (rpcVersion 1).
//!
//! All network I/O runs on one background task owned by [`ObsClient`]; the rest
//! of the agent only sees the [`LiveHub`] it writes, the status channel, and
//! `command()` / `lists()` which go through a channel to that task.
//!
//! Protocol facts (obs-websocket 5.x `docs/generated/protocol.md`):
//! OpCodes `Hello=0 Identify=1 Identified=2 Reidentify=3 Event=5 Request=6
//! RequestResponse=7`; event subscription bits `Scenes=1<<2 Inputs=1<<3
//! Outputs=1<<6 SceneItems=1<<7`; authentication
//! `secret = base64(sha256(password + salt))`,
//! `auth = base64(sha256(secret + challenge))`; close code 4009 is
//! "authentication failed".
//!
//! The password is read from the [`SecretStore`] only when connecting, lives
//! in a [`Secret`] (whose `Debug` prints `***`) and is never logged or put in
//! an error.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio::sync::{Notify, broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::deck::{ActionDef, DeckConfig, ObsOp, StateSource, parse_state_source};
use crate::deck_store::DeckStore;
use crate::live::{LiveHub, ObsSnapshot};
use crate::obs_settings::{ObsSettings, ObsSettingsStore, SecretStore};

/// Scenes | Inputs | Outputs | SceneItems.
const EVENT_SUBSCRIPTIONS: u32 = (1 << 2) | (1 << 3) | (1 << 6) | (1 << 7);
const CLOSE_AUTH_FAILED: u16 = 4009;
const REQUEST_QUEUE: usize = 16;
const MAX_TIMEOUTS_IN_A_ROW: u32 = 3;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// A password in memory. `Debug` never shows it.
struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ObsError {
    #[error("OBS is not connected")]
    NotConnected,
    #[error("OBS rejected the password")]
    AuthFailed,
    #[error("cannot reach OBS: {0}")]
    Unreachable(String),
    #[error("OBS did not answer in time")]
    Timeout,
    #[error("OBS refused the request (code {code}): {comment}")]
    Request { code: i64, comment: String },
    #[error("unexpected answer from OBS: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObsStatus {
    Disabled,
    Connecting,
    Connected,
    AuthFailed,
    Unreachable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObsCommand {
    SetScene(String),
    ToggleRecord,
    ToggleStream,
    ToggleMute(String),
    ToggleSource { scene: String, source: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObsLists {
    pub scenes: Vec<String>,
    pub inputs: Vec<String>,
    /// (scene, source)
    pub items: Vec<(String, String)>,
}

/// What the deck uses, so the client knows which states to track.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watched {
    pub muted: BTreeSet<String>,
    /// (scene, source)
    pub visible: BTreeSet<(String, String)>,
}

/// Collects the input/scene-item names the deck reads state from: `toggleMute`
/// and `toggleSource` actions plus explicit `obs.sourceMuted:<name>` sources.
pub fn watched_from(deck: &DeckConfig) -> Watched {
    let mut w = Watched::default();
    for b in deck.pages.iter().flat_map(|p| &p.buttons) {
        if let ActionDef::Obs { op, scene, source } = &b.action {
            match (op, scene, source) {
                (ObsOp::ToggleMute, _, Some(s)) if !s.is_empty() => {
                    w.muted.insert(s.clone());
                }
                (ObsOp::ToggleSource, Some(sc), Some(s)) if !sc.is_empty() && !s.is_empty() => {
                    w.visible.insert((sc.clone(), s.clone()));
                }
                _ => {}
            }
        }
        if let Some(StateSource::SourceMuted(n)) = b
            .state
            .as_ref()
            .and_then(|s| s.source.as_deref())
            .and_then(|s| parse_state_source(s).ok())
        {
            w.muted.insert(n);
        }
    }
    w
}

/// Keeps `tx` equal to [`watched_from`] of the saved deck: recomputed on every deck change
/// (a missed event also just means "changed"), and the client is only woken when the set
/// really differs. Must run inside a tokio runtime; abort the handle to stop.
pub fn keep_watched_in_sync(deck: Arc<DeckStore>, tx: watch::Sender<Watched>) -> JoinHandle<()> {
    // Subscribe first, then compute: a save in between is seen twice, never missed.
    let mut events = deck.subscribe();
    let push = move |deck: &DeckStore, tx: &watch::Sender<Watched>| {
        let now = watched_from(&deck.get());
        tx.send_if_modified(|w| {
            if *w == now {
                return false;
            }
            *w = now;
            true
        });
    };
    push(&deck, &tx);
    tokio::spawn(async move {
        while let Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) = events.recv().await {
            push(&deck, &tx);
        }
    })
}

/// Timing knobs; `Default` is the spec (2 s doubling to 30 s, 5 s timeout).
#[derive(Debug, Clone, Copy)]
pub struct ObsTiming {
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    pub request_timeout: Duration,
}

impl Default for ObsTiming {
    fn default() -> Self {
        Self {
            backoff_base: Duration::from_secs(2),
            backoff_max: Duration::from_secs(30),
            request_timeout: Duration::from_secs(5),
        }
    }
}

impl ObsTiming {
    fn backoff(&self, attempt: u32) -> Duration {
        self.backoff_base
            .saturating_mul(1u32 << attempt.min(16))
            .min(self.backoff_max)
    }
}

enum Req {
    Command(ObsCommand, oneshot::Sender<Result<(), ObsError>>),
    Lists(oneshot::Sender<Result<ObsLists, ObsError>>),
}

pub struct ObsClient {
    tx: mpsc::Sender<Req>,
    status: watch::Receiver<ObsStatus>,
    reconnect: Arc<Notify>,
    on: Arc<AtomicBool>,
    timing: ObsTiming,
    task: JoinHandle<()>,
}

impl Drop for ObsClient {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl ObsClient {
    /// Starts the background task (must be called inside a tokio runtime).
    pub fn spawn(
        settings: Arc<ObsSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        hub: Arc<LiveHub>,
        watched: watch::Receiver<Watched>,
    ) -> Arc<Self> {
        Self::spawn_with_timing(settings, secrets, hub, watched, ObsTiming::default())
    }

    pub fn spawn_with_timing(
        settings: Arc<ObsSettingsStore>,
        secrets: Arc<dyn SecretStore>,
        hub: Arc<LiveHub>,
        watched: watch::Receiver<Watched>,
        timing: ObsTiming,
    ) -> Arc<Self> {
        let (tx, rx) = mpsc::channel(REQUEST_QUEUE);
        let (status_tx, status) = watch::channel(ObsStatus::Disabled);
        let reconnect = Arc::new(Notify::new());
        let on = Arc::new(AtomicBool::new(true));
        let runner = Runner {
            settings_rx: settings.subscribe(),
            settings,
            secrets,
            hub,
            watched,
            timing,
            status: status_tx,
            rx,
            reconnect: reconnect.clone(),
            on: on.clone(),
        };
        let task = tokio::spawn(runner.run());
        Arc::new(Self {
            tx,
            status,
            reconnect,
            on,
            timing,
            task,
        })
    }

    /// Off, it behaves as if OBS was disabled in the settings, which stay as they are.
    pub fn set_on(&self, on: bool) {
        if self.on.swap(on, Ordering::SeqCst) != on {
            self.reconnect();
        }
    }

    pub fn status(&self) -> watch::Receiver<ObsStatus> {
        self.status.clone()
    }

    /// Reconnects now (use after changing the password in the secret store;
    /// saving the settings does the same).
    pub fn reconnect(&self) {
        self.reconnect.notify_one();
    }

    /// A command is at most three sequential OBS requests.
    fn command_budget(&self) -> Duration {
        self.timing.request_timeout * 4
    }

    /// `lists` makes one request per scene; give it a generous budget.
    fn lists_budget(&self) -> Duration {
        self.timing.request_timeout * 20
    }

    pub async fn command(&self, c: ObsCommand) -> Result<(), ObsError> {
        self.ask(self.command_budget(), |r| Req::Command(c, r))
            .await
    }

    pub async fn lists(&self) -> Result<ObsLists, ObsError> {
        self.ask(self.lists_budget(), Req::Lists).await
    }

    async fn ask<T>(
        &self,
        limit: Duration,
        make: impl FnOnce(oneshot::Sender<Result<T, ObsError>>) -> Req,
    ) -> Result<T, ObsError> {
        if *self.status.borrow() != ObsStatus::Connected {
            return Err(ObsError::NotConnected);
        }
        let (tx, rx) = oneshot::channel();
        tokio::time::timeout(limit, self.tx.send(make(tx)))
            .await
            .map_err(|_| ObsError::Timeout)?
            .map_err(|_| ObsError::NotConnected)?;
        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err(ObsError::NotConnected),
            Err(_) => Err(ObsError::Timeout),
        }
    }

    /// Connects once with `settings` and `password` and returns the OBS version.
    pub async fn test(settings: &ObsSettings, password: Option<&str>) -> Result<String, ObsError> {
        let timing = ObsTiming::default();
        let password = password.map(|p| Secret(p.to_string()));
        let ws = open(
            &settings.host,
            settings.port,
            password.as_ref(),
            timing.request_timeout,
        )
        .await?;
        let mut s = Session::new(ws, timing, Arc::new(LiveHub::new()));
        let v = s.request("GetVersion", None).await?;
        let _ = s.ws.close(None).await;
        v["obsVersion"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| ObsError::Protocol("GetVersion without obsVersion".into()))
    }
}

// ---- background task ----

enum End {
    Reconfigure,
    Failed(ObsError),
    Shutdown,
}

enum Wake {
    Timer,
    Reconfigure,
    Shutdown,
}

struct Runner {
    settings: Arc<ObsSettingsStore>,
    settings_rx: broadcast::Receiver<()>,
    secrets: Arc<dyn SecretStore>,
    hub: Arc<LiveHub>,
    watched: watch::Receiver<Watched>,
    timing: ObsTiming,
    status: watch::Sender<ObsStatus>,
    rx: mpsc::Receiver<Req>,
    reconnect: Arc<Notify>,
    on: Arc<AtomicBool>,
}

async fn reconfigured(settings_rx: &mut broadcast::Receiver<()>, reconnect: &Notify) {
    tokio::select! {
        // Closed cannot happen (we hold the store); lag still means "changed".
        _ = settings_rx.recv() => {}
        _ = reconnect.notified() => {}
    }
}

impl Runner {
    fn set_status(&self, s: ObsStatus) {
        self.status.send_if_modified(|cur| {
            if *cur == s {
                return false;
            }
            *cur = s;
            true
        });
    }

    fn clear_hub(&self) {
        self.hub.update_obs(|o| *o = ObsSnapshot::default());
    }

    /// Waits for `dur` (forever if `None`), answering requests with
    /// `NotConnected`; ends early when settings change or a reconnect is asked.
    async fn wait(&mut self, dur: Option<Duration>) -> Wake {
        let sleep = async {
            match dur {
                Some(d) => tokio::time::sleep(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => return Wake::Timer,
                _ = reconfigured(&mut self.settings_rx, &self.reconnect) => return Wake::Reconfigure,
                req = self.rx.recv() => match req {
                    Some(r) => reject(r),
                    None => return Wake::Shutdown,
                },
            }
        }
    }

    async fn run(mut self) {
        let mut attempt: u32 = 0;
        loop {
            let cfg = self.settings.get();
            if !cfg.enabled || !self.on.load(Ordering::SeqCst) {
                self.clear_hub();
                self.set_status(ObsStatus::Disabled);
                attempt = 0;
                match self.wait(None).await {
                    Wake::Shutdown => return,
                    _ => continue,
                }
            }
            let cur = self.status.borrow().clone();
            if !matches!(cur, ObsStatus::AuthFailed | ObsStatus::Unreachable(_)) {
                self.set_status(ObsStatus::Connecting);
            }
            let (connected_once, end) = self.session(&cfg).await;
            self.clear_hub();
            match end {
                End::Shutdown => return,
                End::Reconfigure => {
                    attempt = 0;
                    continue;
                }
                End::Failed(e) => {
                    tracing::warn!("obs: connection ended: {e}");
                    self.set_status(match &e {
                        ObsError::AuthFailed => ObsStatus::AuthFailed,
                        other => ObsStatus::Unreachable(other.to_string()),
                    });
                    if connected_once {
                        attempt = 0;
                    }
                    let delay = self.timing.backoff(attempt);
                    attempt = attempt.saturating_add(1);
                    match self.wait(Some(delay)).await {
                        Wake::Shutdown => return,
                        Wake::Reconfigure => attempt = 0,
                        Wake::Timer => {}
                    }
                }
            }
        }
    }

    /// One connection, from dial to loss. Returns whether it got fully
    /// connected and why it ended.
    async fn session(&mut self, cfg: &ObsSettings) -> (bool, End) {
        let password = match self.secrets.get() {
            Ok(p) => p.map(Secret),
            Err(e) => {
                tracing::warn!("obs: cannot read the password store: {e}");
                None
            }
        };
        let watched = self.watched.borrow_and_update().clone();
        let (host, port) = (cfg.host.clone(), cfg.port);
        tracing::debug!("obs: connecting to {host}:{port}");
        let timing = self.timing;
        let hub = self.hub.clone();
        let setup = async {
            let ws = open(&host, port, password.as_ref(), timing.request_timeout).await?;
            drop(password);
            let mut s = Session::new(ws, timing, hub);
            s.watched = watched;
            s.fetch_all().await?;
            Ok::<_, ObsError>(s)
        };
        let mut s = tokio::select! {
            r = setup => match r {
                Ok(s) => s,
                Err(e) => return (false, End::Failed(e)),
            },
            _ = reconfigured(&mut self.settings_rx, &self.reconnect) => {
                return (false, End::Reconfigure);
            }
        };
        // Requests queued while we were connecting are stale.
        while let Ok(r) = self.rx.try_recv() {
            reject(r);
        }
        s.live = true;
        s.model.connected = true;
        s.publish();
        self.set_status(ObsStatus::Connected);
        tracing::info!("obs: connected to {host}:{port}");

        let mut watched_open = true;
        loop {
            tokio::select! {
                frame = recv_json(&mut s.ws) => match frame {
                    Ok(v) => s.handle_frame(&v),
                    Err(e) => return (true, End::Failed(e)),
                },
                req = self.rx.recv() => {
                    let Some(req) = req else { return (true, End::Shutdown) };
                    if let Some(e) = s.serve(req).await {
                        return (true, End::Failed(e));
                    }
                }
                _ = reconfigured(&mut self.settings_rx, &self.reconnect) => {
                    return (true, End::Reconfigure);
                }
                ch = self.watched.changed(), if watched_open => match ch {
                    Ok(()) => {
                        let w = self.watched.borrow_and_update().clone();
                        if let Err(e) = s.set_watched(w).await {
                            return (true, End::Failed(e));
                        }
                    }
                    Err(_) => watched_open = false,
                },
            }
            if let Err(e) = s.settle().await {
                return (true, End::Failed(e));
            }
        }
    }
}

fn reject(r: Req) {
    match r {
        Req::Command(_, tx) => {
            let _ = tx.send(Err(ObsError::NotConnected));
        }
        Req::Lists(tx) => {
            let _ = tx.send(Err(ObsError::NotConnected));
        }
    }
}

// ---- handshake ----

/// `base64(sha256(base64(sha256(password + salt)) + challenge))`.
fn auth_response(password: &str, salt: &str, challenge: &str) -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{password}{salt}")));
    STANDARD.encode(Sha256::digest(format!("{secret}{challenge}")))
}

async fn recv_json(ws: &mut Ws) -> Result<Value, ObsError> {
    loop {
        match ws.next().await {
            None => return Err(ObsError::Unreachable("connection closed".into())),
            Some(Err(e)) => return Err(ObsError::Unreachable(e.to_string())),
            Some(Ok(Message::Text(t))) => {
                return serde_json::from_str(&t)
                    .map_err(|_| ObsError::Protocol("a frame is not valid JSON".into()));
            }
            Some(Ok(Message::Close(frame))) => {
                let code = frame.map(|f| u16::from(f.code));
                return Err(match code {
                    Some(CLOSE_AUTH_FAILED) => ObsError::AuthFailed,
                    Some(c) => ObsError::Unreachable(format!("closed by OBS (code {c})")),
                    None => ObsError::Unreachable("closed by OBS".into()),
                });
            }
            Some(Ok(_)) => {}
        }
    }
}

async fn send_json(ws: &mut Ws, v: Value) -> Result<(), ObsError> {
    ws.send(Message::text(v.to_string()))
        .await
        .map_err(|e| ObsError::Unreachable(e.to_string()))
}

/// Dials, answers Hello with Identify and waits for Identified.
async fn open(
    host: &str,
    port: u16,
    password: Option<&Secret>,
    timeout: Duration,
) -> Result<Ws, ObsError> {
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let deadline = Instant::now() + timeout;
    let (mut ws, _) =
        tokio::time::timeout_at(deadline, connect_async(format!("ws://{host}:{port}")))
            .await
            .map_err(|_| ObsError::Unreachable("connection timed out".into()))?
            .map_err(|e| ObsError::Unreachable(e.to_string()))?;

    let hello = tokio::time::timeout_at(deadline, recv_json(&mut ws))
        .await
        .map_err(|_| ObsError::Timeout)??;
    if hello["op"] != 0 {
        return Err(ObsError::Protocol("expected Hello".into()));
    }
    let mut identify = json!({"rpcVersion": 1, "eventSubscriptions": EVENT_SUBSCRIPTIONS});
    if let Some(auth) = hello["d"].get("authentication").filter(|a| !a.is_null()) {
        let (Some(password), Some(salt), Some(challenge)) =
            (password, auth["salt"].as_str(), auth["challenge"].as_str())
        else {
            return Err(ObsError::AuthFailed);
        };
        identify["authentication"] = json!(auth_response(&password.0, salt, challenge));
    }
    send_json(&mut ws, json!({"op": 1, "d": identify})).await?;
    loop {
        let v = tokio::time::timeout_at(deadline, recv_json(&mut ws))
            .await
            .map_err(|_| ObsError::Timeout)??;
        if v["op"] == 2 {
            return Ok(ws);
        }
    }
}

// ---- one live connection ----

struct Session {
    ws: Ws,
    next_id: u64,
    timeout: Duration,
    hub: Arc<LiveHub>,
    watched: Watched,
    model: ObsSnapshot,
    /// (scene, sceneItemId) -> source name, for events that only carry ids.
    ids: HashMap<(String, i64), String>,
    /// Publish to the hub only once the full state is in.
    live: bool,
    /// An event invalidated watched state that must be re-read.
    dirty: bool,
    /// Requests in a row that got no answer.
    timeouts: u32,
}

impl Session {
    fn new(ws: Ws, timing: ObsTiming, hub: Arc<LiveHub>) -> Self {
        Self {
            ws,
            next_id: 0,
            timeout: timing.request_timeout,
            hub,
            watched: Watched::default(),
            model: ObsSnapshot::default(),
            ids: HashMap::new(),
            live: false,
            dirty: false,
            timeouts: 0,
        }
    }

    fn publish(&self) {
        if self.live {
            let m = self.model.clone();
            self.hub.update_obs(|o| *o = m);
        }
    }

    fn handle_frame(&mut self, v: &Value) {
        if v["op"] == 5 {
            self.apply_event(&v["d"]);
        }
    }

    fn apply_event(&mut self, d: &Value) {
        let data = &d["eventData"];
        let str_of = |k: &str| data[k].as_str().map(str::to_string);
        let flag = |k: &str| data[k].as_bool();
        match d["eventType"].as_str().unwrap_or_default() {
            "RecordStateChanged" => {
                if let Some(a) = flag("outputActive") {
                    self.model.recording = a;
                }
            }
            "StreamStateChanged" => {
                if let Some(a) = flag("outputActive") {
                    self.model.streaming = a;
                }
            }
            "CurrentProgramSceneChanged" => {
                if let Some(n) = str_of("sceneName") {
                    self.model.scene = Some(n);
                }
            }
            "InputMuteStateChanged" => {
                if let (Some(n), Some(m)) = (str_of("inputName"), flag("inputMuted"))
                    && self.watched.muted.contains(&n)
                {
                    self.model.muted.insert(n, m);
                }
            }
            "SceneItemEnableStateChanged" => {
                if let (Some(scene), Some(id), Some(on)) = (
                    str_of("sceneName"),
                    data["sceneItemId"].as_i64(),
                    flag("sceneItemEnabled"),
                ) && let Some(source) = self.ids.get(&(scene.clone(), id))
                {
                    self.model.visible.insert((scene, source.clone()), on);
                }
            }
            "SceneNameChanged" => {
                if let Some(old) = str_of("oldSceneName") {
                    self.forget_scene(&old);
                    if self.model.scene.as_deref() == Some(old.as_str()) {
                        self.model.scene = str_of("sceneName");
                    }
                    self.dirty = true;
                }
            }
            "SceneRemoved" => {
                if let Some(n) = str_of("sceneName") {
                    self.forget_scene(&n);
                    self.dirty = true;
                }
            }
            "SceneItemCreated" => {
                // A re-created item has a new id: forget what we knew and
                // look it up again.
                if let (Some(scene), Some(source)) = (str_of("sceneName"), str_of("sourceName")) {
                    self.forget_item(&scene, &source);
                    self.dirty = true;
                }
            }
            "SceneItemRemoved" => {
                if let (Some(scene), Some(source)) = (str_of("sceneName"), str_of("sourceName")) {
                    self.forget_item(&scene, &source);
                }
            }
            "InputNameChanged" => {
                if let Some(old) = str_of("oldInputName") {
                    self.forget_input(&old);
                    self.dirty = true;
                }
            }
            "InputRemoved" => {
                if let Some(n) = str_of("inputName") {
                    self.forget_input(&n);
                }
            }
            _ => return,
        }
        self.publish();
    }

    fn forget_scene(&mut self, scene: &str) {
        self.model.visible.retain(|(sc, _), _| sc != scene);
        self.ids.retain(|(sc, _), _| sc != scene);
    }

    fn forget_item(&mut self, scene: &str, source: &str) {
        self.model
            .visible
            .retain(|(sc, so), _| !(sc == scene && so == source));
        self.ids
            .retain(|(sc, _), so| !(sc == scene && so == source));
    }

    fn forget_input(&mut self, name: &str) {
        self.model.muted.remove(name);
        // A scene item is named after its source.
        self.model.visible.retain(|(_, so), _| so != name);
        self.ids.retain(|_, so| so != name);
    }

    /// Re-reads watched states that an event invalidated.
    async fn settle(&mut self) -> Result<(), ObsError> {
        if std::mem::take(&mut self.dirty) {
            self.fetch_missing().await?;
            self.publish();
        }
        Ok(())
    }

    /// Sends one request and waits for its response, applying any events that
    /// arrive meanwhile.
    async fn request(&mut self, ty: &str, data: Option<Value>) -> Result<Value, ObsError> {
        match self.request_once(ty, data).await {
            Err(ObsError::Timeout) => {
                // One unanswered request only fails that call; several in a
                // row mean the connection is dead.
                self.timeouts += 1;
                if self.timeouts >= MAX_TIMEOUTS_IN_A_ROW {
                    Err(ObsError::Unreachable("OBS stopped answering".into()))
                } else {
                    Err(ObsError::Timeout)
                }
            }
            r => {
                if !matches!(r, Err(ObsError::Unreachable(_) | ObsError::AuthFailed)) {
                    self.timeouts = 0;
                }
                r
            }
        }
    }

    async fn request_once(&mut self, ty: &str, data: Option<Value>) -> Result<Value, ObsError> {
        self.next_id += 1;
        let id = self.next_id.to_string();
        let mut d = json!({"requestType": ty, "requestId": id});
        if let Some(data) = data {
            d["requestData"] = data;
        }
        let deadline = Instant::now() + self.timeout;
        tokio::time::timeout_at(deadline, send_json(&mut self.ws, json!({"op": 6, "d": d})))
            .await
            .map_err(|_| ObsError::Timeout)??;
        loop {
            let v = tokio::time::timeout_at(deadline, recv_json(&mut self.ws))
                .await
                .map_err(|_| ObsError::Timeout)??;
            match v["op"].as_u64() {
                Some(7) if v["d"]["requestId"].as_str() == Some(id.as_str()) => {
                    let st = &v["d"]["requestStatus"];
                    if st["result"].as_bool() == Some(true) {
                        return Ok(v["d"]["responseData"].clone());
                    }
                    return Err(ObsError::Request {
                        code: st["code"].as_i64().unwrap_or(0),
                        comment: st["comment"].as_str().unwrap_or_default().to_string(),
                    });
                }
                Some(5) => self.apply_event(&v["d"]),
                _ => {}
            }
        }
    }

    /// Like `request`, but a refusal from OBS is `Ok(None)`: only transport
    /// failures end the session.
    async fn lenient(&mut self, ty: &str, data: Option<Value>) -> Result<Option<Value>, ObsError> {
        match self.request(ty, data).await {
            Ok(v) => Ok(Some(v)),
            Err(ObsError::Request { .. } | ObsError::Timeout) => Ok(None),
            Err(e) => Err(e),
        }
    }

    async fn fetch_all(&mut self) -> Result<(), ObsError> {
        self.model = ObsSnapshot::default();
        if let Some(v) = self.lenient("GetRecordStatus", None).await? {
            self.model.recording = v["outputActive"].as_bool().unwrap_or(false);
        }
        if let Some(v) = self.lenient("GetStreamStatus", None).await? {
            self.model.streaming = v["outputActive"].as_bool().unwrap_or(false);
        }
        if let Some(v) = self.lenient("GetCurrentProgramScene", None).await? {
            // `sceneName` is current; `currentProgramSceneName` is the
            // deprecated spelling of older 5.x versions.
            self.model.scene = v["sceneName"]
                .as_str()
                .or_else(|| v["currentProgramSceneName"].as_str())
                .map(str::to_string);
        }
        self.fetch_missing().await
    }

    /// Fetches the watched states we do not have yet; forgets unwatched ones.
    async fn fetch_missing(&mut self) -> Result<(), ObsError> {
        let w = self.watched.clone();
        self.model.muted.retain(|k, _| w.muted.contains(k));
        self.model.visible.retain(|k, _| w.visible.contains(k));
        self.ids
            .retain(|(scene, _), src| w.visible.contains(&(scene.clone(), src.clone())));

        for name in &w.muted {
            if self.model.muted.contains_key(name) {
                continue;
            }
            if let Some(v) = self
                .lenient("GetInputMute", Some(json!({"inputName": name})))
                .await?
                && let Some(m) = v["inputMuted"].as_bool()
            {
                self.model.muted.insert(name.clone(), m);
            }
        }
        for (scene, source) in &w.visible {
            let key = (scene.clone(), source.clone());
            if self.model.visible.contains_key(&key) {
                continue;
            }
            let Some(id) = self.item_id(scene, source).await? else {
                continue;
            };
            if let Some(v) = self
                .lenient(
                    "GetSceneItemEnabled",
                    Some(json!({"sceneName": scene, "sceneItemId": id})),
                )
                .await?
                && let Some(on) = v["sceneItemEnabled"].as_bool()
            {
                self.model.visible.insert(key, on);
            }
        }
        Ok(())
    }

    async fn item_id(&mut self, scene: &str, source: &str) -> Result<Option<i64>, ObsError> {
        let v = self
            .lenient(
                "GetSceneItemId",
                Some(json!({"sceneName": scene, "sourceName": source})),
            )
            .await?;
        let id = v.and_then(|v| v["sceneItemId"].as_i64());
        if let Some(id) = id {
            self.ids.insert((scene.to_string(), id), source.to_string());
        }
        Ok(id)
    }

    async fn set_watched(&mut self, w: Watched) -> Result<(), ObsError> {
        self.watched = w;
        self.fetch_missing().await?;
        self.publish();
        Ok(())
    }

    /// Runs one queued request; returns an error only when the connection
    /// itself is no longer usable.
    async fn serve(&mut self, req: Req) -> Option<ObsError> {
        match req {
            Req::Command(c, reply) => {
                if reply.is_closed() {
                    return None; // the caller gave up; do not act late
                }
                let r = self.exec(c).await;
                let fatal = fatal(&r);
                let _ = reply.send(r);
                fatal
            }
            Req::Lists(reply) => {
                if reply.is_closed() {
                    return None;
                }
                let r = self.lists().await;
                let fatal = fatal(&r);
                let _ = reply.send(r);
                fatal
            }
        }
    }

    async fn exec(&mut self, c: ObsCommand) -> Result<(), ObsError> {
        match c {
            ObsCommand::SetScene(n) => {
                self.request("SetCurrentProgramScene", Some(json!({"sceneName": n})))
                    .await?;
            }
            ObsCommand::ToggleRecord => {
                self.request("ToggleRecord", None).await?;
            }
            ObsCommand::ToggleStream => {
                self.request("ToggleStream", None).await?;
            }
            ObsCommand::ToggleMute(n) => {
                self.request("ToggleInputMute", Some(json!({"inputName": n})))
                    .await?;
            }
            ObsCommand::ToggleSource { scene, source } => {
                let v = self
                    .request(
                        "GetSceneItemId",
                        Some(json!({"sceneName": scene, "sourceName": source})),
                    )
                    .await?;
                let id = v["sceneItemId"]
                    .as_i64()
                    .ok_or_else(|| ObsError::Protocol("GetSceneItemId without id".into()))?;
                let v = self
                    .request(
                        "GetSceneItemEnabled",
                        Some(json!({"sceneName": scene, "sceneItemId": id})),
                    )
                    .await?;
                let current = v["sceneItemEnabled"].as_bool().ok_or_else(|| {
                    ObsError::Protocol("GetSceneItemEnabled without value".into())
                })?;
                self.request(
                    "SetSceneItemEnabled",
                    Some(json!({
                        "sceneName": scene,
                        "sceneItemId": id,
                        "sceneItemEnabled": !current,
                    })),
                )
                .await?;
            }
        }
        Ok(())
    }

    async fn lists(&mut self) -> Result<ObsLists, ObsError> {
        let names = |v: &Value, list: &str, key: &str| -> Vec<String> {
            v[list]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e[key].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        let v = self.request("GetSceneList", None).await?;
        let scenes = names(&v, "scenes", "sceneName");
        let v = self.request("GetInputList", None).await?;
        let inputs = names(&v, "inputs", "inputName");
        let mut items = Vec::new();
        for scene in &scenes {
            if let Some(v) = self
                .lenient("GetSceneItemList", Some(json!({"sceneName": scene})))
                .await?
            {
                for source in names(&v, "sceneItems", "sourceName") {
                    items.push((scene.clone(), source));
                }
            }
        }
        Ok(ObsLists {
            scenes,
            inputs,
            items,
        })
    }
}

fn fatal<T>(r: &Result<T, ObsError>) -> Option<ObsError> {
    match r {
        Err(ObsError::Request { .. } | ObsError::Protocol(_) | ObsError::Timeout) => None,
        Err(e) => Some(e.clone()),
        Ok(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_formula_steps() {
        // Regression pin of the v5 formula (computed from the spec's steps,
        // not copied from OBS): secret = b64(sha256(pw+salt)), auth = b64(sha256(secret+challenge)).
        let secret = STANDARD.encode(Sha256::digest("pwsalt"));
        let want = STANDARD.encode(Sha256::digest(format!("{secret}chal")));
        assert_eq!(auth_response("pw", "salt", "chal"), want);
    }

    #[test]
    fn backoff_doubles_to_the_cap() {
        let t = ObsTiming::default();
        let secs: Vec<_> = (0..7).map(|a| t.backoff(a).as_secs()).collect();
        assert_eq!(secs, [2, 4, 8, 16, 30, 30, 30]);
    }

    #[test]
    fn secret_debug_is_masked() {
        assert_eq!(format!("{:?}", Secret("hunter2".into())), "***");
    }
}
