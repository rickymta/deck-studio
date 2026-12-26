//! Decides which phone is the camera, and what the host and the phones are told.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use deckstudio_plugin::{HostMessage, PluginMessage};
use serde_json::{Value, json};

use crate::backlog::Backlog;
use crate::phone::{self, Format, FromPhone};
use crate::preview::Request;
use crate::screen::Screen;
use crate::settings::{Facing, Settings};

/// How often [`App::tick`] is to be called.
pub const TICK: Duration = Duration::from_secs(1);
/// Between two requests for a key frame.
const KEY_FRAME_PAUSE: Duration = Duration::from_millis(500);
/// A phone that was told to stop leaves by itself, or is sent away after this.
const LEAVE: Duration = Duration::from_secs(3);
/// The last picture is not shown for longer than this.
const FROZEN: Duration = Duration::from_secs(5);
/// Windows usually makes the camera in less than a second.
const CAMERA: Duration = Duration::from_secs(8);
/// A phone that was asked for its other camera uses it by then, or has none.
const SWITCH: Duration = Duration::from_secs(3);
/// The preview window is gone when it has not asked for a picture for so long.
const PREVIEW: Duration = Duration::from_secs(3);

#[derive(Debug, PartialEq)]
pub enum Out {
    Message(PluginMessage),
    ToPhone {
        stream: u32,
        bytes: Vec<u8>,
    },
    /// To be answered as soon as there is a picture.
    Preview(Request),
}

struct Sender {
    device_id: String,
    name: String,
    format: Option<Format>,
    /// The camera it uses, which can be switched on the phone, or was just asked to use.
    facing: Option<Facing>,
    /// When it was asked to use the other camera; until it says that it does.
    switching: Option<Instant>,
    /// Pictures since the last tick.
    pictures: u32,
    fps: u32,
}

pub struct App {
    data_dir: PathBuf,
    settings: Settings,
    backlog: Arc<Backlog>,
    screen: Arc<Screen>,
    /// `None` until Windows has answered.
    camera: Option<Result<(), String>>,
    /// Whether a program shows the camera.
    in_use: bool,
    /// When the preview window last asked, while it is there.
    previewed: Option<Instant>,
    /// The phone whose camera is shown, by its stream.
    sender: Option<(u32, Sender)>,
    /// Phones that were told to stop.
    leaving: HashMap<u32, Instant>,
    needs_key_frame: bool,
    asked_key_frame: Option<Instant>,
    ticked: Instant,
    started: Instant,
    told: Option<Value>,
    out: Vec<Out>,
}

impl App {
    pub fn new(
        data_dir: PathBuf,
        settings: Settings,
        backlog: Arc<Backlog>,
        screen: Arc<Screen>,
        now: Instant,
    ) -> Self {
        screen.set_mirror(settings.mirror);
        Self {
            data_dir,
            settings,
            backlog,
            screen,
            camera: None,
            in_use: false,
            previewed: None,
            sender: None,
            leaving: HashMap::new(),
            needs_key_frame: false,
            asked_key_frame: None,
            ticked: now,
            started: now,
            told: None,
            out: Vec::new(),
        }
    }

    /// What is to be sent since the last call, a changed state included.
    pub fn take_out(&mut self) -> Vec<Out> {
        if let Some(camera) = &self.camera {
            let state = json!({
                "camera": if camera.is_ok() { "ready" } else { "error" },
                "error": camera.as_ref().err(),
                "source": self.sender.as_ref().map(|(_, sender)| {
                    let format = sender.format.as_ref();
                    json!({
                        "deviceId": sender.device_id,
                        "name": sender.name,
                        "width": format.map_or(0, |f| f.width),
                        "height": format.map_or(0, |f| f.height),
                        "fps": sender.fps,
                        "facing": sender.facing,
                    })
                }),
                "inUse": self.in_use,
                "settings": self.settings,
            });
            if self.told.as_ref() != Some(&state) {
                self.told = Some(state.clone());
                self.message(PluginMessage::State { state });
            }
        }
        std::mem::take(&mut self.out)
    }

    pub fn host(&mut self, message: HostMessage, now: Instant) {
        match message {
            HostMessage::Call { id, method, params } if method == "preview" => {
                let request = Request::new(id, &params, &self.settings);
                self.look(|app| app.previewed = Some(now), now);
                self.out.push(Out::Preview(request));
            }
            HostMessage::Call { id, method, params } => {
                let error = self.call(&method, params, now).err();
                let result = Value::Null;
                self.message(PluginMessage::Reply { id, result, error });
            }
            HostMessage::Open {
                stream,
                device_id,
                device_name,
            } => self.open(stream, device_id, device_name, now),
            HostMessage::Close { stream } => {
                self.leaving.remove(&stream);
                if self.sender.as_ref().is_some_and(|(s, _)| *s == stream) {
                    self.sender = None;
                    self.backlog.reset();
                }
            }
            // Handled by who reads them.
            HostMessage::Hello { .. } | HostMessage::Shutdown {} => {}
        }
    }

    fn call(&mut self, method: &str, params: Value, now: Instant) -> Result<(), String> {
        match method {
            "start" => {
                let device_id = params["deviceId"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or("No phone was chosen.")?;
                if self
                    .sender
                    .as_ref()
                    .is_some_and(|(_, s)| s.device_id == device_id)
                {
                    return Ok(());
                }
                self.stop(now);
                self.message(PluginMessage::Tell {
                    device_id: device_id.to_owned(),
                    data: json!({ "type": "start" }),
                });
                Ok(())
            }
            "stop" => {
                self.stop(now);
                Ok(())
            }
            "settings" => {
                let settings: Settings = serde_json::from_value(params)
                    .ok()
                    .filter(Settings::valid)
                    .ok_or("The webcam cannot use these settings.")?;
                settings
                    .save(&self.data_dir)
                    .map_err(|e| format!("The webcam settings could not be saved: {e}"))?;
                self.screen.set_mirror(settings.mirror);
                let before = std::mem::replace(&mut self.settings, settings);
                let same_for_phone = Settings {
                    mirror: before.mirror,
                    ..self.settings.clone()
                } == before;
                let Some((stream, sender)) = &mut self.sender else {
                    return Ok(());
                };
                let (stream, facing) = (*stream, self.settings.facing);
                let used =
                    (sender.facing.as_mut()).map_or(facing, |used| std::mem::replace(used, facing));
                // The phone keeps the camera that was chosen on it until it is asked for
                // another one than before: ask for the one it uses first.
                if used != facing {
                    sender.switching = Some(now);
                }
                let overrule = used != facing && before.facing == facing;
                if overrule {
                    let as_it_is = Settings {
                        facing: used,
                        ..before
                    };
                    self.tell_phone(stream, phone::settings(&as_it_is));
                }
                if overrule || !same_for_phone {
                    self.tell_phone(stream, phone::settings(&self.settings));
                }
                Ok(())
            }
            _ => Err(format!("The webcam does not know “{method}”.")),
        }
    }

    /// Whoever comes last is the camera: the user has just chosen it, here or on the phone.
    fn open(&mut self, stream: u32, device_id: String, name: String, now: Instant) {
        if let Some((old, sender)) = self.sender.take() {
            if sender.device_id == device_id {
                // The same phone again. "Stop" could reach its new connection.
                self.message(PluginMessage::Close { stream: old });
            } else {
                self.send_away(old, now);
            }
        }
        self.backlog.reset();
        self.tell_phone(stream, phone::settings(&self.settings));
        let sender = Sender {
            device_id,
            name,
            format: None,
            facing: None,
            switching: None,
            pictures: 0,
            fps: 0,
        };
        self.sender = Some((stream, sender));
    }

    fn stop(&mut self, now: Instant) {
        if let Some((stream, _)) = self.sender.take() {
            self.send_away(stream, now);
            self.backlog.reset();
        }
    }

    fn send_away(&mut self, stream: u32, now: Instant) {
        self.tell_phone(stream, phone::stop());
        self.leaving.insert(stream, now);
    }

    pub fn data(&mut self, stream: u32, bytes: Vec<u8>, now: Instant) {
        let Some((_, sender)) = self.sender.as_mut().filter(|(s, _)| *s == stream) else {
            return;
        };
        match phone::parse(&bytes) {
            Some(FromPhone::Format(format)) => {
                self.backlog.rotation(format.rotation);
                sender.facing = Some(format.facing);
                sender.switching = None;
                sender.format = Some(format);
            }
            Some(FromPhone::Picture { key }) if sender.format.is_some() => {
                sender.pictures = sender.pictures.saturating_add(1);
                if key {
                    self.needs_key_frame = false;
                }
                if self.backlog.picture(key, bytes) {
                    self.need_key_frame(now);
                }
            }
            _ => {}
        }
    }

    /// The decoder cannot go on without one.
    pub fn need_key_frame(&mut self, now: Instant) {
        self.needs_key_frame = true;
        let asked = self.asked_key_frame;
        if asked.is_some_and(|at| now.duration_since(at) < KEY_FRAME_PAUSE) {
            return;
        }
        if let Some((stream, _)) = self.sender {
            self.asked_key_frame = Some(now);
            self.tell_phone(stream, phone::key_frame());
        }
    }

    pub fn set_camera(&mut self, camera: Result<(), String>) {
        self.camera = Some(camera);
    }

    /// Whether a program shows the camera.
    pub fn set_in_use(&mut self, in_use: bool, now: Instant) {
        self.look(|app| app.in_use = in_use, now);
    }

    /// Pictures are decoded only while a program or the preview window shows them.
    fn look(&mut self, change: impl FnOnce(&mut Self), now: Instant) {
        let looks = |app: &Self| app.in_use || app.previewed.is_some();
        let before = looks(self);
        change(self);
        let after = looks(self);
        if before == after {
            return;
        }
        self.backlog.set_in_use(after);
        if after {
            self.need_key_frame(now);
        } else {
            self.needs_key_frame = false;
            // It would be old when somebody looks again.
            self.screen.clear();
        }
    }

    pub fn tick(&mut self, now: Instant) {
        let time = now.duration_since(self.ticked).as_secs_f64();
        if time > 0.0
            && let Some((_, sender)) = &mut self.sender
        {
            sender.fps = (f64::from(sender.pictures) / time).round() as u32;
            sender.pictures = 0;
        }
        self.ticked = now;
        if let Some((_, sender)) = &mut self.sender
            && let Some(asked) = sender.switching
            && now.duration_since(asked) >= SWITCH
        {
            // The phone only speaks when something changes.
            sender.facing = sender.format.as_ref().map(|f| f.facing);
            sender.switching = None;
        }
        if (self.previewed).is_some_and(|at| now.duration_since(at) >= PREVIEW) {
            self.look(|app| app.previewed = None, now);
        }
        if self.needs_key_frame {
            self.need_key_frame(now);
        }
        self.screen.clear_after(FROZEN);
        let late = self
            .leaving
            .extract_if(|_, since| now.duration_since(*since) >= LEAVE);
        self.out.extend(
            late.map(|(stream, _)| Out::Message(PluginMessage::Close { stream }))
                .collect::<Vec<_>>(),
        );
        if self.camera.is_none() && now.duration_since(self.started) >= CAMERA {
            self.camera = Some(Err("Windows has not made the camera yet.".to_owned()));
        }
    }

    fn message(&mut self, message: PluginMessage) {
        self.out.push(Out::Message(message));
    }

    fn tell_phone(&mut self, stream: u32, bytes: Vec<u8>) {
        self.out.push(Out::ToPhone { stream, bytes });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlog::Job;
    use tempfile::TempDir;

    struct Test {
        app: App,
        now: Instant,
        backlog: Arc<Backlog>,
        dir: TempDir,
    }

    fn test() -> Test {
        let dir = tempfile::tempdir().unwrap();
        let (backlog, now) = (Arc::new(Backlog::default()), Instant::now());
        let mut app = App::new(
            dir.path().to_owned(),
            Settings::default(),
            backlog.clone(),
            Arc::default(),
            now,
        );
        app.set_camera(Ok(()));
        app.take_out();
        Test {
            app,
            now,
            backlog,
            dir,
        }
    }

    impl Test {
        fn call(&mut self, method: &str, params: Value) -> Option<String> {
            let method = method.to_owned();
            let call = HostMessage::Call {
                id: 1,
                method,
                params,
            };
            self.app.host(call, self.now);
            let reply = self.app.out.pop();
            match reply {
                Some(Out::Message(PluginMessage::Reply { id: 1, error, .. })) => error,
                other => panic!("{other:?}"),
            }
        }

        fn open(&mut self, stream: u32, device: &str) {
            let open = HostMessage::Open {
                stream,
                device_id: device.to_owned(),
                device_name: format!("Phone {device}"),
            };
            self.app.host(open, self.now);
        }

        fn format(&mut self, stream: u32, rotation: u32) {
            self.format_of(stream, rotation, "back");
        }

        fn format_of(&mut self, stream: u32, rotation: u32, facing: &str) {
            let format = json!({"type":"format","codec":"h264","width":640,"height":480,
                "fps":30,"rotation":rotation,"facing":facing});
            let mut bytes = vec![0];
            bytes.extend(format.to_string().bytes());
            self.app.data(stream, bytes, self.now);
        }

        fn picture(&mut self, stream: u32, key: bool) {
            let mut bytes = vec![1; phone::PICTURE_HEADER + 1];
            bytes[1] = u8::from(key);
            self.app.data(stream, bytes, self.now);
        }

        fn pass(&mut self, time: Duration) {
            self.now += time;
            self.app.tick(self.now);
        }

        /// The state, if it changed, and everything else.
        fn out(&mut self) -> (Option<Value>, Vec<Out>) {
            let mut out = self.app.take_out();
            match out.pop() {
                Some(Out::Message(PluginMessage::State { state })) => (Some(state), out),
                last => {
                    out.extend(last);
                    (None, out)
                }
            }
        }
    }

    fn to_phone(stream: u32, bytes: Vec<u8>) -> Out {
        Out::ToPhone { stream, bytes }
    }

    fn tell_start(device: &str) -> Out {
        Out::Message(PluginMessage::Tell {
            device_id: device.to_owned(),
            data: json!({"type":"start"}),
        })
    }

    #[test]
    fn shows_what_it_receives() {
        let mut t = test();
        assert_eq!(t.call("start", json!({"deviceId":"a"})), None);
        assert_eq!(t.out(), (None, vec![tell_start("a")]));

        t.open(1, "a");
        let (state, out) = t.out();
        assert_eq!(out, [to_phone(1, phone::settings(&Settings::default()))]);
        let source = json!({"deviceId":"a","name":"Phone a","width":0,"height":0,"fps":0,
            "facing":null});
        assert_eq!(
            state.unwrap(),
            json!({"camera":"ready","error":null,"source":source,"inUse":false,
                "settings":{"width":1280,"height":720,"fps":30,"bitrate":4_000_000,
                    "facing":"back","mirror":false}})
        );

        t.format(1, 90);
        for _ in 0..50 {
            t.picture(1, true);
        }
        t.pass(Duration::from_secs(2));
        let source = t.out().0.unwrap()["source"].clone();
        assert_eq!(source["width"], 640);
        assert_eq!(source["fps"], 25);

        // Already the camera: nothing to do.
        assert_eq!(t.call("start", json!({"deviceId":"a"})), None);
        assert_eq!(t.out(), (None, vec![]));

        t.app.host(HostMessage::Close { stream: 1 }, t.now);
        assert_eq!(t.out().0.unwrap()["source"], Value::Null);
    }

    #[test]
    fn only_one_phone_sends() {
        let mut t = test();
        t.open(1, "a");
        t.out();
        assert_eq!(t.call("start", json!({"deviceId":"b"})), None);
        let (state, out) = t.out();
        assert_eq!(state.unwrap()["source"], Value::Null);
        assert_eq!(out, [to_phone(1, phone::stop()), tell_start("b")]);
        t.open(2, "b");
        t.out();

        // One more, started on the phone itself.
        t.open(3, "c");
        let (state, out) = t.out();
        assert_eq!(state.unwrap()["source"]["deviceId"], "c");
        assert_eq!(out[0], to_phone(2, phone::stop()));

        // Phone a left by itself, phone b does not.
        t.app.host(HostMessage::Close { stream: 1 }, t.now);
        t.pass(LEAVE);
        let close = |stream| Out::Message(PluginMessage::Close { stream });
        assert_eq!(t.out().1, [close(2)]);
        t.pass(LEAVE);
        assert_eq!(t.out().1, []);

        // The same phone, back after its connection broke, is not told to stop.
        t.open(4, "c");
        let settings = phone::settings(&Settings::default());
        assert_eq!(t.out().1, [close(3), to_phone(4, settings)]);

        assert_eq!(t.call("stop", json!({})), None);
        assert_eq!(t.out().1, [to_phone(4, phone::stop())]);
        assert_eq!(t.call("stop", json!({})), None);
        assert_eq!(t.out().1, []);
    }

    #[test]
    fn asks_for_key_frames_when_someone_looks() {
        let mut t = test();
        t.open(1, "a");
        t.format(1, 0);
        t.picture(1, false);
        t.out();
        t.app.set_in_use(true, t.now);
        let (state, out) = t.out();
        assert_eq!(state.unwrap()["inUse"], true);
        assert_eq!(out, [to_phone(1, phone::key_frame())]);

        // Not with every picture, but again when none comes.
        t.picture(1, false);
        t.picture(1, false);
        assert_eq!(t.out().1, []);
        t.pass(TICK);
        assert_eq!(t.out().1, [to_phone(1, phone::key_frame())]);
        t.picture(1, true);
        t.pass(TICK);
        assert_eq!(t.out().1, []);
        assert_eq!(t.backlog.next(), Job::Reset);
        assert_eq!(t.backlog.next(), Job::Rotation(0));
        assert!(matches!(t.backlog.next(), Job::Picture(_)));
    }

    #[test]
    fn the_preview_is_not_a_program() {
        let mut t = test();
        t.open(1, "a");
        t.format(1, 0);
        t.out();
        let ask = |t: &mut Test| {
            let (method, params) = ("preview".to_owned(), json!({ "seen": 7 }));
            let id = 5;
            t.app.host(HostMessage::Call { id, method, params }, t.now);
        };
        let request = Request {
            call: 5,
            seen: Some(7),
            width: 640,
            height: 360,
        };
        ask(&mut t);
        // No new state: `inUse` is about programs.
        let key_frame = to_phone(1, phone::key_frame());
        assert_eq!(t.out(), (None, vec![key_frame, Out::Preview(request)]));
        t.picture(1, true);
        ask(&mut t);
        assert_eq!(t.out(), (None, vec![Out::Preview(request)]));

        let decodes = |t: &mut Test| {
            while !matches!(t.backlog.next(), Job::Picture(_)) {}
            t.picture(1, true);
            !t.backlog.is_empty()
        };
        assert!(decodes(&mut t));
        // A program comes and goes; the window goes on.
        t.app.set_in_use(true, t.now);
        t.app.set_in_use(false, t.now);
        assert!(decodes(&mut t));
        // The window is closed while a program looks.
        t.app.set_in_use(true, t.now);
        t.pass(PREVIEW);
        assert!(decodes(&mut t));
        // Now nobody looks.
        t.app.set_in_use(false, t.now);
        assert!(t.backlog.is_empty());
        t.picture(1, true);
        assert!(t.backlog.is_empty());
        // The window alone, closed.
        ask(&mut t);
        t.picture(1, true);
        assert!(!t.backlog.is_empty());
        t.pass(PREVIEW);
        assert!(t.backlog.is_empty());
    }

    #[test]
    fn settings_reach_the_phone_and_the_disk() {
        let mut t = test();
        t.open(1, "a");
        t.out();
        let mut settings = json!({"width":1920,"height":1080,"fps":24,"bitrate":8_000_000,
            "facing":"front","mirror":false});
        assert_eq!(t.call("settings", settings.clone()), None);
        let (state, out) = t.out();
        assert_eq!(state.unwrap()["settings"], settings);
        let (saved, _) = Settings::load(t.dir.path());
        assert_eq!(out, [to_phone(1, phone::settings(&saved))]);

        // Mirroring is done here.
        settings["mirror"] = true.into();
        assert_eq!(t.call("settings", settings.clone()), None);
        assert_eq!(t.out().1, []);
        assert!(Settings::load(t.dir.path()).0.mirror);

        settings["width"] = 100_000.into();
        assert!(t.call("settings", settings.clone()).is_some());
        settings.as_object_mut().unwrap().remove("width");
        assert!(t.call("settings", settings).is_some());
        assert_eq!(t.out(), (None, vec![]));
    }

    #[test]
    fn shows_and_overrules_the_camera_chosen_on_the_phone() {
        let mut t = test();
        let back = Settings::default();
        let front = Settings {
            facing: Facing::Front,
            ..back.clone()
        };
        let choose = |t: &mut Test, s: &Settings| {
            assert_eq!(t.call("settings", serde_json::to_value(s).unwrap()), None);
            let (state, out) = t.out();
            (state.map(|s| s["source"]["facing"].clone()), out)
        };
        t.open(1, "a");
        t.format(1, 0);
        t.out();

        // Switched on the phone: shown, and nobody is told anything.
        t.format_of(1, 0, "front");
        let (state, out) = t.out();
        let state = state.unwrap();
        assert_eq!(state["source"]["facing"], "front");
        assert_eq!(state["settings"]["facing"], "back");
        assert_eq!(out, []);

        // The phone takes only another `facing` than the last one for a wish.
        assert_eq!(
            choose(&mut t, &back),
            (
                Some("back".into()),
                vec![
                    to_phone(1, phone::settings(&front)),
                    to_phone(1, phone::settings(&back)),
                ]
            )
        );
        // On its way already.
        assert_eq!(choose(&mut t, &back), (None, vec![]));
        t.format(1, 0);
        assert_eq!(t.out(), (None, vec![]));

        // What the phone does already is no news to it, but is saved.
        t.format_of(1, 0, "front");
        t.out();
        assert_eq!(
            choose(&mut t, &front),
            (
                Some("front".into()),
                vec![to_phone(1, phone::settings(&front))]
            )
        );
        // A phone that has only this camera goes on without a word.
        assert_eq!(choose(&mut t, &back).0, Some("back".into()));
        t.pass(TICK);
        assert_eq!(t.out(), (None, vec![]));
        t.pass(SWITCH);
        assert_eq!(t.out().0.unwrap()["source"]["facing"], "front");
    }

    #[test]
    fn survives_nonsense() {
        let mut t = test();
        assert!(t.call("start", json!({})).is_some());
        assert!(t.call("start", json!([1])).is_some());
        assert!(t.call("fly", Value::Null).is_some());
        t.app.host(HostMessage::Close { stream: 9 }, t.now);
        t.app.data(9, vec![1; 100], t.now);
        t.open(1, "a");
        t.out();
        // Pictures before a format, and noise.
        t.picture(1, true);
        t.app.data(1, vec![], t.now);
        t.app.data(1, vec![0xff; 5000], t.now);
        t.pass(TICK);
        assert_eq!(t.out(), (None, vec![]));
    }

    #[test]
    fn says_when_there_is_no_camera() {
        let mut t = test();
        t.app.set_camera(Err("No.".to_owned()));
        let state = t.out().0.unwrap();
        assert_eq!(
            (&state["camera"], &state["error"]),
            (&json!("error"), &json!("No."))
        );

        t.app.camera = None;
        t.pass(TICK);
        assert_eq!(t.out(), (None, vec![]));
        t.pass(CAMERA);
        assert_eq!(t.out().0.unwrap()["camera"], "error");
    }
}
