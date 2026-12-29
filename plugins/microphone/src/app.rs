//! Decides which phone is the microphone, and what the host, the phones and the player are told.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use deckstudio_plugin::{HostMessage, PluginMessage};
use serde_json::{Value, json};

use crate::MS;
use crate::outputs::{Output, choose};
use crate::phone::{self, FromPhone};
use crate::playback::Playback;
use crate::settings::Settings;
use crate::voice::Voice;

/// How often [`App::tick`] is to be called while [`App::busy`].
pub const TICK: Duration = Duration::from_millis(100);
/// A phone that was told to stop leaves by itself, or is sent away after this.
const LEAVE: Duration = Duration::from_secs(3);
/// Without sound for this long the level is 0.
const SILENT: Duration = Duration::from_millis(300);

#[derive(Debug, PartialEq)]
pub enum Out {
    Message(PluginMessage),
    ToPhone {
        stream: u32,
        bytes: Vec<u8>,
    },
    /// Play to the output with this id, or to none.
    Play(Option<String>),
}

struct Sender {
    device_id: String,
    name: String,
    /// It said what it sends, and this version can play that.
    ready: bool,
    heard: Option<Instant>,
    /// When the next sound should have been recorded, in µs by the clock of the phone.
    next: Option<u64>,
}

pub struct App {
    data_dir: PathBuf,
    settings: Settings,
    playback: Arc<Playback>,
    for_link: Arc<Playback>,
    voice: Voice,
    /// Or why they are not known; `None` until Windows has answered.
    outputs: Option<Result<Vec<Output>, String>>,
    /// Why DeckStudio's own microphone is not among them although it should be.
    problem: Option<String>,
    /// Why the output does not work.
    output_error: Option<String>,
    phone_error: Option<&'static str>,
    /// The phone that is the microphone, by its stream.
    sender: Option<(u32, Sender)>,
    /// Phones that were told to stop.
    leaving: HashMap<u32, Instant>,
    level: u8,
    playing_to: Option<String>,
    /// SoundStudio takes the phone, so the cable that it uses itself gets nothing.
    linked: bool,
    told: Option<Value>,
    out: Vec<Out>,
}

impl App {
    /// `for_link` is what SoundStudio gets.
    pub fn new(
        data_dir: PathBuf,
        settings: Settings,
        playback: Arc<Playback>,
        for_link: Arc<Playback>,
    ) -> Self {
        Self {
            data_dir,
            voice: Voice::new(settings.factor()),
            settings,
            playback,
            for_link,
            outputs: None,
            problem: None,
            output_error: None,
            phone_error: None,
            sender: None,
            leaving: HashMap::new(),
            level: 0,
            playing_to: None,
            linked: false,
            told: None,
            out: Vec::new(),
        }
    }

    /// Whether time matters.
    pub fn busy(&self) -> bool {
        self.sender.is_some() || !self.leaving.is_empty()
    }

    /// Whether a phone is the microphone.
    pub fn sending(&self) -> bool {
        self.sender.is_some()
    }

    pub fn set_linked(&mut self, linked: bool) {
        self.linked = linked;
    }

    /// Where the sound goes, besides SoundStudio.
    fn playable(&self) -> Option<&Output> {
        // In the cable of SoundStudio the phone would be mixed in with the music.
        self.output().filter(|o| !self.linked || o.own())
    }

    fn output(&self) -> Option<&Output> {
        let outputs = self.outputs.as_ref()?.as_ref().ok()?;
        choose(outputs, self.settings.output.as_deref())
    }

    /// Why no sound arrives where it should.
    fn error(&self) -> Option<&str> {
        // SoundStudio gets the phone without any output.
        let unlisted = self.outputs.as_ref().and_then(|o| o.as_ref().err());
        let unlisted = unlisted.filter(|_| !self.linked);
        let missing = self.settings.output.is_some() && self.output().is_none();
        self.phone_error
            .or(unlisted.map(String::as_str))
            .or(missing.then_some(CHOSEN_MISSING))
            .or(self.output_error.as_deref())
    }

    /// What is to be sent now, and the new state if it changed.
    pub fn take_out(&mut self) -> Vec<Out> {
        let play_to = self.sending().then(|| self.playable()).flatten();
        let play_to = play_to.map(|o| o.id.clone());
        if play_to != self.playing_to {
            self.playing_to.clone_from(&play_to);
            self.output_error = None;
            self.out.push(Out::Play(play_to));
        }
        if let Some(outputs) = &self.outputs {
            let state = json!({
                "outputs": outputs.as_deref().unwrap_or_default(),
                "output": self.playable(),
                "error": self.error(),
                "driverError": self.problem,
                "soundStudio": self.linked,
                "source": self.sender.as_ref().map(|(_, sender)| {
                    json!({ "deviceId": sender.device_id, "name": sender.name })
                }),
                "level": self.level,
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
                    self.take_sender();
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
                let is_sender = |(_, s): &(u32, Sender)| s.device_id == device_id;
                if self.sender.as_ref().is_some_and(is_sender) {
                    return Ok(());
                }
                if self.outputs.is_some() && self.output().is_none() {
                    let chosen = self.settings.output.is_some();
                    return Err((if chosen { CHOSEN_MISSING } else { NO_CABLE }).to_owned());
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
                    .ok_or("The microphone cannot use these settings.")?;
                settings
                    .save(&self.data_dir)
                    .map_err(|e| format!("The microphone settings could not be saved: {e}"))?;
                self.voice.set_gain(settings.factor());
                let before = std::mem::replace(&mut self.settings, settings);
                if before.noise_suppression != self.settings.noise_suppression
                    && let Some((stream, _)) = &self.sender
                {
                    self.tell_phone(*stream, phone::settings(self.settings.noise_suppression));
                }
                Ok(())
            }
            _ => Err(format!("The microphone does not know “{method}”.")),
        }
    }

    /// Whoever comes last is the microphone: the user has just chosen it, here or on the phone.
    fn open(&mut self, stream: u32, device_id: String, name: String, now: Instant) {
        if let Some((old, sender)) = self.take_sender() {
            if sender.device_id == device_id {
                // The same phone again. "Stop" could reach its new connection.
                self.message(PluginMessage::Close { stream: old });
            } else {
                self.send_away(old, now);
            }
        }
        self.phone_error = None;
        self.tell_phone(stream, phone::settings(self.settings.noise_suppression));
        let sender = Sender {
            device_id,
            name,
            ready: false,
            next: None,
            heard: None,
        };
        self.sender = Some((stream, sender));
    }

    fn take_sender(&mut self) -> Option<(u32, Sender)> {
        let sender = self.sender.take()?;
        self.playback.clear();
        self.for_link.clear();
        self.voice = Voice::new(self.settings.factor());
        self.level = 0;
        Some(sender)
    }

    fn stop(&mut self, now: Instant) {
        self.phone_error = None;
        if let Some((stream, _)) = self.take_sender() {
            self.send_away(stream, now);
        }
    }

    fn send_away(&mut self, stream: u32, now: Instant) {
        self.tell_phone(stream, phone::stop());
        self.leaving.insert(stream, now);
    }

    pub fn data(&mut self, stream: u32, bytes: &[u8], now: Instant) {
        let Some((_, sender)) = self.sender.as_mut().filter(|(s, _)| *s == stream) else {
            return;
        };
        match phone::parse(bytes) {
            Some(FromPhone::Format { known: true }) => sender.ready = true,
            Some(FromPhone::Format { known: false }) => {
                self.stop(now);
                self.phone_error = Some(UNKNOWN_FORMAT);
            }
            Some(FromPhone::Sound { at, mut samples }) if sender.ready => {
                sender.heard = Some(now);
                let skipped = sender.next.map_or(0, |next| at.saturating_sub(next));
                let skipped = skipped.min(1_000_000) as usize * MS / 1000;
                sender.next = Some(at.saturating_add((samples.len() * 1000 / MS) as u64));
                self.voice.process(&mut samples);
                for to in [&self.playback, &self.for_link] {
                    to.skipped(skipped);
                    to.push(&samples);
                }
            }
            _ => {}
        }
    }

    /// The outputs there are now, or why Windows does not say.
    pub fn set_outputs(&mut self, outputs: Result<Vec<Output>, String>) {
        self.outputs = Some(outputs);
    }

    pub fn set_problem(&mut self, problem: Option<String>) {
        self.problem = problem;
    }

    /// Whether the output with this id plays.
    pub fn set_playing(&mut self, id: &str, result: Result<(), String>) {
        if self.playing_to.as_deref() == Some(id) {
            self.output_error = result.err();
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if let Some((_, sender)) = &self.sender {
            let silent = |heard| now.duration_since(heard) >= SILENT;
            if sender.heard.is_none_or(silent) {
                self.level = 0;
            } else if sender
                .heard
                .is_some_and(|heard| now.duration_since(heard) < TICK)
            {
                self.level = self.voice.take_level();
            }
        }
        let late = self
            .leaving
            .extract_if(|_, since| now.duration_since(*since) >= LEAVE);
        self.out.extend(
            late.map(|(stream, _)| Out::Message(PluginMessage::Close { stream }))
                .collect::<Vec<_>>(),
        );
    }

    fn message(&mut self, message: PluginMessage) {
        self.out.push(Out::Message(message));
    }

    fn tell_phone(&mut self, stream: u32, bytes: Vec<u8>) {
        self.out.push(Out::ToPhone { stream, bytes });
    }
}

const NO_CABLE: &str = "No virtual cable is installed. Install VB-CABLE first.";
const CHOSEN_MISSING: &str =
    "The chosen output is not connected. Connect it, or choose another one.";
const UNKNOWN_FORMAT: &str = "The phone sends its sound in a way this version does not know. Install the latest DeckStudio on the phone and on this computer.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::Feed;
    use tempfile::TempDir;

    struct Test {
        app: App,
        now: Instant,
        playback: Arc<Playback>,
        dir: TempDir,
    }

    fn cable() -> Output {
        let name = "CABLE Input (VB-Audio Virtual Cable)".to_owned();
        Output::new("cable".to_owned(), name, "")
    }

    fn speakers() -> Output {
        Output::new("speakers".to_owned(), "Speakers".to_owned(), "")
    }

    fn test() -> Test {
        let dir = tempfile::tempdir().unwrap();
        let playback = Arc::<Playback>::default();
        let mut app = App::new(
            dir.path().to_owned(),
            Settings::default(),
            playback.clone(),
            Arc::default(),
        );
        assert_eq!(app.take_out(), []);
        app.set_outputs(Ok(vec![speakers(), cable()]));
        app.take_out();
        Test {
            app,
            now: Instant::now(),
            playback,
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
            match self.app.out.pop() {
                Some(Out::Message(PluginMessage::Reply { id: 1, error, .. })) => error,
                other => panic!("{other:?}"),
            }
        }

        fn set(&mut self, change: impl FnOnce(&mut Settings)) -> Option<String> {
            let mut settings = self.app.settings.clone();
            change(&mut settings);
            self.call("settings", serde_json::to_value(settings).unwrap())
        }

        fn open(&mut self, stream: u32, device: &str) {
            let open = HostMessage::Open {
                stream,
                device_id: device.to_owned(),
                device_name: format!("Phone {device}"),
            };
            self.app.host(open, self.now);
        }

        fn format(&mut self, stream: u32, codec: &str) {
            let format = json!({"type":"format","codec":codec,"sampleRate":48000,"channels":1,
                "frameMs":10});
            let mut bytes = vec![0];
            bytes.extend(format.to_string().bytes());
            self.app.data(stream, &bytes, self.now);
        }

        fn sound(&mut self, stream: u32) {
            self.sound_of(stream, 1);
        }

        /// 10 ms of sound, recorded this many ms after the clock of the phone began.
        fn sound_of(&mut self, stream: u32, ms: u64) {
            let mut bytes = vec![1];
            bytes.extend((ms * 1000).to_be_bytes());
            bytes.extend([0, 0x40].repeat(480));
            self.app.data(stream, &bytes, self.now);
        }

        /// Whether anything of the phone would be played.
        fn plays(&self) -> bool {
            let mut block = [0.0; 960];
            Feed::new(48_000, 1).fill(&self.playback, &mut block);
            // Not the end of what played before.
            block.last() != Some(&0.0)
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

    fn play(id: &str) -> Out {
        Out::Play(Some(id.to_owned()))
    }

    fn tell_start(device: &str) -> Out {
        Out::Message(PluginMessage::Tell {
            device_id: device.to_owned(),
            data: json!({"type":"start"}),
        })
    }

    #[test]
    fn the_cable_is_left_alone_while_soundstudio_takes_the_phone() {
        let mut t = test();
        t.open(1, "a");
        t.out();
        t.app.set_linked(true);
        let (state, out) = t.out();
        assert_eq!(out, [Out::Play(None)]);
        assert_eq!(state.unwrap()["soundStudio"], true);
        // Then it does not matter whether there is a cable.
        t.app.set_outputs(Err("Broken.".to_owned()));
        assert_eq!(t.out().0.unwrap()["error"], Value::Null);
        t.app.set_outputs(Ok(vec![speakers(), cable()]));
        t.app.set_linked(false);
        assert_eq!(t.out().1, [play("cable")]);
    }

    #[test]
    fn a_cable_of_its_own_gets_the_phone_besides_soundstudio() {
        let mut t = test();
        let own = Output::new(
            "a".to_owned(),
            "CABLE-A Input".to_owned(),
            "VB-Audio Cable A",
        );
        t.app.set_outputs(Ok(vec![speakers(), cable(), own]));
        t.set(|s| s.output = Some("a".to_owned()));
        t.open(1, "a");
        assert!(t.out().1.contains(&play("a")));
        t.app.set_linked(true);
        let (state, out) = t.out();
        let state = state.unwrap();
        assert_eq!(out, []);
        assert_eq!(state["soundStudio"], true);
        assert_eq!(state["output"]["id"], "a");
        // Calls would be silent without it.
        t.app.set_outputs(Ok(vec![speakers(), cable()]));
        let (state, out) = t.out();
        assert_eq!(out, [Out::Play(None)]);
        assert_eq!(state.unwrap()["error"], CHOSEN_MISSING);
        // Nor is a speaker that was chosen fed twice.
        t.set(|s| s.output = Some("speakers".to_owned()));
        let (state, out) = t.out();
        assert_eq!(out, []);
        assert_eq!(state.unwrap()["output"], Value::Null);
    }

    #[test]
    fn plays_the_phone_into_the_cable() {
        let mut t = test();
        assert_eq!(t.call("start", json!({"deviceId":"a"})), None);
        assert_eq!(t.out(), (None, vec![tell_start("a")]));
        assert!(!t.app.busy());

        t.open(1, "a");
        let (state, out) = t.out();
        assert_eq!(out, [to_phone(1, phone::settings(true)), play("cable")]);
        assert_eq!(
            state.unwrap(),
            json!({
                "outputs": [
                    {"id":"speakers","name":"Speakers","virtual":false,"recording":null},
                    {"id":"cable","name":"CABLE Input (VB-Audio Virtual Cable)","virtual":true,"recording":null},
                ],
                "output": {"id":"cable","name":"CABLE Input (VB-Audio Virtual Cable)","virtual":true,"recording":null},
                "error": null,
                "driverError": null,
                "soundStudio": false,
                "source": {"deviceId":"a","name":"Phone a"},
                "level": 0,
                "settings": {"output":null,"gain":100,"muted":false,"noiseSuppression":true},
            })
        );

        assert!(t.app.busy());
        // Not before it says what it sends.
        t.sound(1);
        t.format(1, "pcm16");
        assert!(!t.plays());
        for _ in 0..10 {
            t.sound(1);
        }
        assert!(t.plays());
        t.pass(Duration::from_millis(50));
        assert!(t.out().0.unwrap()["level"].as_u64().unwrap() > 80);
        t.pass(SILENT);
        assert_eq!(t.out().0.unwrap()["level"], 0);

        t.app.host(HostMessage::Close { stream: 1 }, t.now);
        let (state, out) = t.out();
        assert_eq!(out, [Out::Play(None)]);
        assert_eq!(state.unwrap()["source"], Value::Null);
        assert!(!t.app.busy());
        assert!(!t.plays());
    }

    #[test]
    fn a_pause_of_the_phone_is_not_a_slow_network() {
        // The phone opens its microphone again, or its sound is 260 ms late.
        for (after, plays) in [(300, true), (40, false)] {
            let mut t = test();
            t.open(1, "a");
            t.format(1, "pcm16");
            let mut feed = Feed::new(48_000, 1);
            let mut block = [0.0; 480];
            for i in 0..4 {
                t.sound_of(1, i * 10);
            }
            for _ in 0..30 {
                feed.fill(&t.playback, &mut block);
            }
            assert_eq!(block, [0.0; 480]);
            for i in 0..6 {
                t.sound_of(1, after + i * 10);
            }
            feed.fill(&t.playback, &mut block);
            assert_eq!(block[479] > 0.1, plays, "{after}");
        }
    }

    #[test]
    fn another_phone_stops_the_one_before() {
        let mut t = test();
        t.open(1, "a");
        t.out();
        assert_eq!(t.call("start", json!({"deviceId":"a"})), None);
        assert_eq!(t.out(), (None, vec![]));

        t.open(2, "b");
        let (state, out) = t.out();
        assert_eq!(
            out,
            [
                to_phone(1, phone::stop()),
                to_phone(2, phone::settings(true))
            ]
        );
        assert_eq!(state.unwrap()["source"]["deviceId"], "b");
        t.format(1, "pcm16");
        t.sound(1);
        assert!(!t.plays());

        // The one that does not leave is sent away.
        t.pass(LEAVE);
        let close = |stream| Out::Message(PluginMessage::Close { stream });
        assert_eq!(t.out().1, [close(1)]);

        // The same phone again takes over from its old connection.
        t.open(3, "b");
        assert_eq!(t.out().1, [close(2), to_phone(3, phone::settings(true))]);

        assert_eq!(t.call("stop", json!({})), None);
        let (state, out) = t.out();
        assert_eq!(out, [to_phone(3, phone::stop()), Out::Play(None)]);
        assert_eq!(state.unwrap()["source"], Value::Null);
        t.app.host(HostMessage::Close { stream: 3 }, t.now);
        assert!(!t.app.busy());
    }

    #[test]
    fn never_plays_to_a_speaker_nobody_chose() {
        let mut t = test();
        t.app.set_outputs(Ok(vec![speakers()]));
        let state = t.out().0.unwrap();
        assert_eq!(
            (&state["output"], &state["error"]),
            (&Value::Null, &Value::Null)
        );
        let error = t.call("start", json!({"deviceId":"a"}));
        assert_eq!(error.as_deref(), Some(NO_CABLE));
        // The phone can still come by itself.
        t.open(1, "a");
        assert_eq!(t.out().1, [to_phone(1, phone::settings(true))]);
        // The user installs the cable.
        t.app.set_outputs(Ok(vec![speakers(), cable()]));
        assert_eq!(t.out().1, [play("cable")]);
        // The user wants the speakers.
        assert_eq!(t.set(|s| s.output = Some("speakers".to_owned())), None);
        assert_eq!(t.out().1, [play("speakers")]);
    }

    #[test]
    fn waits_for_an_output_that_is_gone() {
        let mut t = test();
        t.set(|s| s.output = Some("speakers".to_owned()));
        t.open(1, "a");
        assert!(t.out().1.contains(&play("speakers")));
        t.app.set_playing("speakers", Err("Broken.".to_owned()));
        assert_eq!(t.out().0.unwrap()["error"], "Broken.");
        // Not the cable: the user chose something else.
        t.app.set_outputs(Ok(vec![cable()]));
        let (state, out) = t.out();
        assert_eq!(out, [Out::Play(None)]);
        assert_eq!(state.unwrap()["error"], CHOSEN_MISSING);
        t.app.set_outputs(Ok(vec![speakers(), cable()]));
        let (state, out) = t.out();
        assert_eq!(out, [play("speakers")]);
        assert_eq!(state.unwrap()["error"], Value::Null);
        // Late news of another output.
        t.app.set_playing("cable", Err("Broken.".to_owned()));
        assert_eq!(t.out(), (None, vec![]));
    }

    #[test]
    fn keeps_and_uses_the_settings() {
        let mut t = test();
        t.open(1, "a");
        t.format(1, "pcm16");
        t.out();
        assert_eq!(t.set(|s| s.noise_suppression = false), None);
        assert_eq!(t.out().1, [to_phone(1, phone::settings(false))]);
        assert_eq!(t.set(|s| s.muted = true), None);
        let (state, out) = t.out();
        assert_eq!(out, []);
        assert_eq!(state.unwrap()["settings"]["muted"], true);
        for _ in 0..50 {
            t.sound(1);
        }
        assert!(!t.plays());
        assert_eq!(Settings::load(t.dir.path()).0, t.app.settings);

        let before = t.app.settings.clone();
        assert!(t.set(|s| s.gain = 401).is_some());
        assert!(t.call("settings", json!({"gain":100})).is_some());
        assert_eq!(t.app.settings, before);
    }

    #[test]
    fn says_what_is_wrong() {
        let mut t = test();
        assert!(t.call("start", json!({})).is_some());
        assert!(t.call("dance", json!({})).is_some());
        t.open(1, "a");
        t.out();
        t.format(1, "opus");
        let (state, out) = t.out();
        assert_eq!(out, [to_phone(1, phone::stop()), Out::Play(None)]);
        assert_eq!(state.unwrap()["error"], UNKNOWN_FORMAT);
        t.open(2, "a");
        assert_eq!(t.out().0.unwrap()["error"], Value::Null);
        t.app.set_outputs(Err("Windows does not say.".to_owned()));
        assert_eq!(t.out().0.unwrap()["error"], "Windows does not say.");
    }

    #[test]
    fn garbage_changes_nothing() {
        let mut t = test();
        t.open(1, "a");
        t.format(1, "pcm16");
        t.out();
        for garbage in [&[][..], &[0], &[1], &[7; 100], b"\0{\"type\":\"format\"}"] {
            t.app.data(1, garbage, t.now);
            t.app.data(9, garbage, t.now);
        }
        t.app.host(HostMessage::Close { stream: 9 }, t.now);
        assert_eq!(t.out(), (None, vec![]));
    }
}
