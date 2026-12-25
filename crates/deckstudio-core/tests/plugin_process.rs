//! The host side of one plugin process, against the `fake_plugin` example.

#[path = "support/plugin.rs"]
mod plugin;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use deckstudio_core::plugins::process::{Launch, Listener, Process, Status, Timing};
use plugin::{set_mode, wait_for};
use serde_json::{Value, json};

#[derive(Default)]
struct Heard {
    changes: AtomicUsize,
    told: Mutex<Vec<(String, String, Value)>>,
}

impl Listener for Heard {
    fn changed(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }
    fn tell(&self, plugin: &str, device_id: &str, data: Value) {
        let told = (plugin.to_owned(), device_id.to_owned(), data);
        self.told.lock().unwrap().push(told);
    }
}

struct Rig {
    dir: tempfile::TempDir,
    heard: Arc<Heard>,
    process: Process,
}

fn timing() -> Timing {
    Timing {
        ready: Duration::from_secs(10),
        reply: Duration::from_secs(10),
        stop: Duration::from_secs(5),
        restart: vec![Duration::from_millis(50); 3],
    }
}

fn start(mode: &str, timing: Timing) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(plugin::program(), dir.path().join(plugin::file_name())).unwrap();
    set_mode(dir.path(), mode);
    let heard = Arc::new(Heard::default());
    let process = Process::start(
        Launch {
            id: "fake".to_owned(),
            name: "Fake".to_owned(),
            dir: dir.path().to_owned(),
            program: plugin::file_name(),
            data_dir: dir.path().join("data"),
            app_version: "1.2.3".to_owned(),
        },
        timing,
        heard.clone(),
    );
    Rig {
        dir,
        heard,
        process,
    }
}

impl Rig {
    fn wait(&self, status: Status) {
        wait_for(&format!("{status:?}"), || {
            self.process.view().status == status
        });
    }
    async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.process.call(method, params).await
    }
}

/// The program, unless it is still running (Windows does not let go of it then).
fn is_gone(dir: &Path) -> bool {
    !cfg!(windows) || std::fs::remove_file(dir.join(plugin::file_name())).is_ok()
}

#[tokio::test]
async fn it_starts_says_hello_and_ends_by_itself() {
    let rig = start("", timing());
    assert_eq!(rig.process.view().status, Status::Starting);
    rig.wait(Status::Running);
    let data_dir = rig.dir.path().join("data");
    assert!(data_dir.is_dir(), "the folder is there before the plugin");
    assert_eq!(
        rig.call("hello", Value::Null).await,
        Ok(json!({"protocol": 1, "appVersion": "1.2.3", "dataDir": data_dir}))
    );
    rig.process.stop();
    assert_eq!(rig.process.view().status, Status::Off);
    assert!(rig.dir.path().join("ended").exists(), "it was not killed");
    assert!(rig.call("echo", json!(1)).await.is_err());
}

#[tokio::test]
async fn calls_get_their_own_answers() {
    let rig = start("", timing());
    rig.wait(Status::Running);
    let (a, b, c) = tokio::join!(
        rig.call("echo", json!("a")),
        rig.call("fail", json!({})),
        rig.call("echo", json!({"b": 2})),
    );
    assert_eq!(a, Ok(json!("a")));
    assert_eq!(b, Err("No camera.".to_owned()));
    assert_eq!(c, Ok(json!({"b": 2})));
}

#[tokio::test]
async fn a_call_without_an_answer_times_out() {
    let reply = Duration::from_millis(200);
    let rig = start("", Timing { reply, ..timing() });
    rig.wait(Status::Running);
    let error = rig.call("silence", json!({})).await.unwrap_err();
    assert!(error.contains("Fake"), "{error}");
    assert_eq!(rig.call("echo", json!(1)).await, Ok(json!(1)));
}

#[tokio::test]
async fn state_and_tell_are_passed_on() {
    let rig = start("", timing());
    rig.wait(Status::Running);
    assert_eq!(rig.process.view().state, None);
    let before = rig.heard.changes.load(Ordering::SeqCst);
    rig.call("state", json!({"n": 1})).await.unwrap();
    assert_eq!(rig.process.view().state, Some(json!({"n": 1})));
    assert_eq!(rig.heard.changes.load(Ordering::SeqCst), before + 1);
    rig.call("state", json!({"n": 1})).await.unwrap();
    let same = rig.heard.changes.load(Ordering::SeqCst);
    assert_eq!(same, before + 1, "nothing changed");

    let start = json!({"type": "start"});
    rig.call("tell", json!({"deviceId": "d1", "data": start}))
        .await
        .unwrap();
    let told = ("fake".to_owned(), "d1".to_owned(), start);
    assert_eq!(*rig.heard.told.lock().unwrap(), [told]);
    rig.process.stop();
    assert_eq!(rig.process.view().state, None);
}

#[tokio::test]
async fn a_crash_ends_the_call_and_starts_it_again() {
    let rig = start("", timing());
    rig.wait(Status::Running);
    let mut phone = rig.process.open("d1", "Pixel").unwrap();
    assert!(rig.call("crash", json!({})).await.is_err());
    assert_eq!(phone.recv().await, None, "the phone is let go");
    wait_for("the restart", || {
        let view = rig.process.view();
        view.status == Status::Running && view.error.is_none()
    });
    assert_eq!(rig.call("echo", json!(1)).await, Ok(json!(1)));
}

#[test]
fn it_gives_up_after_the_last_restart() {
    let rig = start("crash", timing());
    rig.wait(Status::Failed);
    let error = rig.process.view().error.unwrap();
    assert!(error.contains("Fake") && error.contains('3'), "{error}");
    rig.process.stop();
}

#[test]
fn it_waits_before_a_restart_and_can_be_stopped_meanwhile() {
    let restart = vec![Duration::from_secs(60)];
    let rig = start(
        "crash",
        Timing {
            restart,
            ..timing()
        },
    );
    wait_for("the crash", || rig.process.view().error.is_some());
    assert_eq!(rig.process.view().status, Status::Starting);
    rig.process.stop();
    assert_eq!(rig.process.view().status, Status::Off);
}

#[test]
fn one_that_never_gets_ready_is_killed() {
    let rig = start(
        "silent",
        Timing {
            ready: Duration::from_millis(200),
            restart: vec![],
            ..timing()
        },
    );
    rig.wait(Status::Failed);
    wait_for("its end", || is_gone(rig.dir.path()));
}

#[test]
fn a_hung_one_is_killed() {
    let stop = Duration::from_millis(300);
    let rig = start("hang", Timing { stop, ..timing() });
    rig.wait(Status::Running);
    let started = Instant::now();
    rig.process.stop();
    assert!(started.elapsed() >= stop, "it had its time");
    assert!(is_gone(rig.dir.path()));
}

#[tokio::test]
async fn a_bad_frame_counts_as_a_crash() {
    let restart = vec![];
    let rig = start(
        "",
        Timing {
            restart,
            ..timing()
        },
    );
    rig.wait(Status::Running);
    assert!(rig.call("garbage", json!({})).await.is_err());
    rig.wait(Status::Failed);
    wait_for("its end", || is_gone(rig.dir.path()));
}

#[test]
fn a_program_that_is_not_there_fails() {
    let dir = tempfile::tempdir().unwrap();
    let process = Process::start(
        Launch {
            id: "fake".to_owned(),
            name: "Fake".to_owned(),
            dir: dir.path().to_owned(),
            program: "nothing-here".to_owned(),
            data_dir: dir.path().join("data"),
            app_version: "1.2.3".to_owned(),
        },
        timing(),
        Arc::new(Heard::default()),
    );
    wait_for("failed", || process.view().status == Status::Failed);
}

#[tokio::test]
async fn phones_get_their_own_stream() {
    let rig = start("", timing());
    rig.wait(Status::Running);
    let mut one = rig.process.open("d1", "Pixel").unwrap();
    let mut two = rig.process.open("d2", "Moto").unwrap();
    assert!(one.send(b"a") && two.send(b"b") && one.send(b"c"));
    assert_eq!(one.recv().await.unwrap(), b"!a");
    assert_eq!(one.recv().await.unwrap(), b"!c");
    assert_eq!(two.recv().await.unwrap(), b"!b");

    drop(one);
    wait_for("the plugin to know", || {
        let state = rig.process.view().state.unwrap_or_default();
        state["phones"] == json!([{"stream": two.number(), "id": "d2", "name": "Moto"}])
    });
    let three = rig.process.open("d1", "Pixel").unwrap();
    assert!(three.number() > two.number(), "numbers are not used twice");
}

#[tokio::test]
async fn a_phone_can_be_sent_away() {
    let rig = start("", timing());
    rig.wait(Status::Running);
    let mut one = rig.process.open("d1", "Pixel").unwrap();
    let mut two = rig.process.open("d2", "Moto").unwrap();
    rig.call("close", json!({"stream": one.number()}))
        .await
        .unwrap();
    assert_eq!(one.recv().await, None);
    assert!(!one.send(b"late"));
    rig.process.drop_device("d2");
    assert_eq!(two.recv().await, None);
    wait_for("the plugin to know", || {
        rig.process.view().state == Some(json!({"phones": []}))
    });
}

#[tokio::test]
async fn a_phone_is_dropped_when_the_plugin_does_not_keep_up() {
    let stop = Duration::from_millis(100);
    let rig = start("hang", Timing { stop, ..timing() });
    rig.wait(Status::Running);
    let phone = rig.process.open("d1", "Pixel").unwrap();
    let mib = vec![0; 1024 * 1024];
    let sent = (0..100).take_while(|_| phone.send(&mib)).count();
    assert!((8..=10).contains(&sent), "{sent} MiB were taken");
}
