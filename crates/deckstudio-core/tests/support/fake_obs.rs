//! A scripted obs-websocket v5 server for tests.
#![allow(dead_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

pub const SALT: &str = "test-salt-value";
pub const CHALLENGE: &str = "test-challenge-value";

/// The v5 formula, written independently of the client.
pub fn expected_auth(password: &str, salt: &str, challenge: &str) -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{password}{salt}")));
    STANDARD.encode(Sha256::digest(format!("{secret}{challenge}")))
}

#[derive(Clone, Debug)]
pub struct Item {
    pub scene: String,
    pub source: String,
    pub id: i64,
    pub enabled: bool,
}

#[derive(Default)]
pub struct FakeState {
    pub password: Option<String>,
    pub recording: bool,
    pub streaming: bool,
    pub scene: String,
    pub muted: HashMap<String, bool>,
    pub scenes: Vec<String>,
    pub items: Vec<Item>,
    /// Every request received: (requestType, requestData).
    pub requests: Vec<(String, Value)>,
    /// `d` of every Identify received.
    pub identifies: Vec<Value>,
    pub connections: usize,
    /// Request types that get no response at all.
    pub hang: Vec<String>,
    /// GetCurrentProgramScene answers only with `sceneName` (obs-websocket 5.4+).
    pub scene_name_only: bool,
}

#[derive(Clone)]
enum Push {
    Event(Value),
    Kick,
}

pub struct FakeObs {
    pub addr: SocketAddr,
    pub state: Arc<Mutex<FakeState>>,
    push: broadcast::Sender<Push>,
    refuse: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for FakeObs {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeObs {
    pub async fn start(password: Option<&str>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(FakeState {
            password: password.map(str::to_string),
            scene: "Main".into(),
            scenes: vec!["Main".into(), "Game".into()],
            ..FakeState::default()
        }));
        let (push, _) = broadcast::channel(64);
        let refuse = Arc::new(AtomicBool::new(false));
        let task = {
            let (state, push, refuse) = (state.clone(), push.clone(), refuse.clone());
            tokio::spawn(async move {
                loop {
                    let Ok((stream, _)) = listener.accept().await else {
                        return;
                    };
                    if refuse.load(Ordering::SeqCst) {
                        drop(stream);
                        continue;
                    }
                    let (state, rx) = (state.clone(), push.subscribe());
                    tokio::spawn(async move {
                        let Ok(ws) = accept_async(stream).await else {
                            return;
                        };
                        serve(ws, state, rx).await;
                    });
                }
            })
        };
        Self {
            addr,
            state,
            push,
            refuse,
            task,
        }
    }

    pub fn with(&self, f: impl FnOnce(&mut FakeState)) {
        f(&mut self.state.lock().unwrap());
    }

    pub fn event(&self, event_type: &str, data: Value) {
        let _ = self.push.send(Push::Event(json!({
            "op": 5,
            "d": {"eventType": event_type, "eventIntent": 0, "eventData": data}
        })));
    }

    /// Drops every connected client.
    pub fn kick(&self) {
        let _ = self.push.send(Push::Kick);
    }

    /// New connections are dropped before the handshake while set.
    pub fn refuse(&self, on: bool) {
        self.refuse.store(on, Ordering::SeqCst);
    }

    pub fn requests(&self) -> Vec<(String, Value)> {
        self.state.lock().unwrap().requests.clone()
    }

    pub fn connections(&self) -> usize {
        self.state.lock().unwrap().connections
    }
}

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

async fn serve(mut ws: Ws, state: Arc<Mutex<FakeState>>, mut rx: broadcast::Receiver<Push>) {
    let password = state.lock().unwrap().password.clone();
    let mut hello = json!({"obsWebSocketVersion": "5.5.0", "rpcVersion": 1});
    if password.is_some() {
        hello["authentication"] = json!({"challenge": CHALLENGE, "salt": SALT});
    }
    if ws
        .send(Message::text(json!({"op": 0, "d": hello}).to_string()))
        .await
        .is_err()
    {
        return;
    }
    // Identify.
    let Some(Ok(Message::Text(t))) = ws.next().await else {
        return;
    };
    let msg: Value = serde_json::from_str(&t).unwrap();
    assert_eq!(msg["op"], 1);
    let d = msg["d"].clone();
    state.lock().unwrap().identifies.push(d.clone());
    if let Some(pw) = &password {
        let want = expected_auth(pw, SALT, CHALLENGE);
        if d["authentication"].as_str() != Some(want.as_str()) {
            let _ = ws
                .send(Message::Close(Some(CloseFrame {
                    code: CloseCode::from(4009),
                    reason: "Authentication failed.".into(),
                })))
                .await;
            return;
        }
    }
    state.lock().unwrap().connections += 1;
    if ws
        .send(Message::text(
            json!({"op": 2, "d": {"negotiatedRpcVersion": 1}}).to_string(),
        ))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            m = ws.next() => {
                let Some(Ok(m)) = m else { return };
                let Message::Text(t) = m else { continue };
                let v: Value = serde_json::from_str(&t).unwrap();
                if v["op"] != 6 { continue }
                let d = &v["d"];
                let ty = d["requestType"].as_str().unwrap().to_string();
                let data = d.get("requestData").cloned().unwrap_or(Value::Null);
                let (ok, resp) = {
                    let mut s = state.lock().unwrap();
                    s.requests.push((ty.clone(), data.clone()));
                    if s.hang.contains(&ty) {
                        continue;
                    }
                    handle(&mut s, &ty, &data)
                };
                let status = if ok {
                    json!({"result": true, "code": 100})
                } else {
                    json!({"result": false, "code": 600, "comment": "No such thing"})
                };
                let mut out = json!({"op": 7, "d": {
                    "requestType": ty, "requestId": d["requestId"], "requestStatus": status}});
                if ok { out["d"]["responseData"] = resp; }
                if ws.send(Message::text(out.to_string())).await.is_err() { return }
            }
            p = rx.recv() => match p {
                Ok(Push::Event(e)) => {
                    if ws.send(Message::text(e.to_string())).await.is_err() { return }
                }
                Ok(Push::Kick) | Err(broadcast::error::RecvError::Closed) => return,
                Err(_) => {}
            }
        }
    }
}

fn find<'a>(s: &'a mut FakeState, scene: &str, id: i64) -> Option<&'a mut Item> {
    s.items.iter_mut().find(|i| i.scene == scene && i.id == id)
}

fn handle(s: &mut FakeState, ty: &str, d: &Value) -> (bool, Value) {
    let name = |k: &str| d[k].as_str().unwrap_or_default().to_string();
    match ty {
        "GetRecordStatus" => (true, json!({"outputActive": s.recording})),
        "GetStreamStatus" => (true, json!({"outputActive": s.streaming})),
        "GetCurrentProgramScene" if s.scene_name_only => (true, json!({"sceneName": s.scene})),
        "GetCurrentProgramScene" => (
            true,
            json!({"currentProgramSceneName": s.scene, "sceneName": s.scene}),
        ),
        "GetInputMute" => match s.muted.get(&name("inputName")) {
            Some(m) => (true, json!({"inputMuted": m})),
            None => (false, Value::Null),
        },
        "GetSceneItemId" => {
            let (scene, source) = (name("sceneName"), name("sourceName"));
            match s
                .items
                .iter()
                .find(|i| i.scene == scene && i.source == source)
            {
                Some(i) => (true, json!({"sceneItemId": i.id})),
                None => (false, Value::Null),
            }
        }
        "GetSceneItemEnabled" => {
            match find(
                s,
                &name("sceneName"),
                d["sceneItemId"].as_i64().unwrap_or(-1),
            ) {
                Some(i) => (true, json!({"sceneItemEnabled": i.enabled})),
                None => (false, Value::Null),
            }
        }
        "SetCurrentProgramScene" => {
            s.scene = name("sceneName");
            (true, Value::Null)
        }
        "ToggleRecord" => {
            s.recording = !s.recording;
            (true, json!({"outputActive": s.recording}))
        }
        "ToggleStream" => {
            s.streaming = !s.streaming;
            (true, json!({"outputActive": s.streaming}))
        }
        "ToggleInputMute" => {
            let n = name("inputName");
            match s.muted.get_mut(&n) {
                Some(m) => {
                    *m = !*m;
                    (true, json!({"inputMuted": *m}))
                }
                None => (false, Value::Null),
            }
        }
        "SetSceneItemEnabled" => {
            let enabled = d["sceneItemEnabled"].as_bool().unwrap_or(false);
            match find(
                s,
                &name("sceneName"),
                d["sceneItemId"].as_i64().unwrap_or(-1),
            ) {
                Some(i) => {
                    i.enabled = enabled;
                    (true, Value::Null)
                }
                None => (false, Value::Null),
            }
        }
        "GetSceneList" => (
            true,
            json!({"scenes": s.scenes.iter().map(|n| json!({"sceneName": n})).collect::<Vec<_>>()}),
        ),
        "GetInputList" => (
            true,
            json!({"inputs": s.muted.keys().map(|n| json!({"inputName": n})).collect::<Vec<_>>()}),
        ),
        "GetSceneItemList" => {
            let scene = name("sceneName");
            (
                true,
                json!({"sceneItems": s.items.iter().filter(|i| i.scene == scene)
                    .map(|i| json!({"sourceName": i.source, "sceneItemId": i.id}))
                    .collect::<Vec<_>>()}),
            )
        }
        "GetVersion" => (true, json!({"obsVersion": "30.2.3"})),
        _ => (false, Value::Null),
    }
}
