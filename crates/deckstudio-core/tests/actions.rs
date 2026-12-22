//! Dispatcher behaviour of command / power / brightness / timer / monitor buttons.
mod support;

use std::sync::Arc;

use deckstudio_core::deck::{ActionDef, BrightnessOp, ButtonDef, Metric, PowerOp, command_hash};
use deckstudio_core::deck_store::DeckStore;
use deckstudio_core::dispatcher::{DeviceSession, DispatchError, Dispatcher};
use deckstudio_core::launcher::{LaunchCall, RecordingLauncher};
use deckstudio_core::live::{LiveHub, live_view};
use deckstudio_core::protocol::ButtonMode;
use deckstudio_core::runner::{FakeBrightness, RecordingPower, RecordingRunner};
use deckstudio_core::timers::{FakeClock, Timers};
use support::rig::{FakeObs, FakeOut, button, single_page_deck};

struct T {
    d: Dispatcher,
    runner: Arc<RecordingRunner>,
    power: Arc<RecordingPower>,
    brightness: Arc<FakeBrightness>,
    launcher: Arc<RecordingLauncher>,
    timers: Arc<Timers>,
    clock: Arc<FakeClock>,
    hub: Arc<LiveHub>,
    _dir: tempfile::TempDir,
}

fn rig(buttons: Vec<ButtonDef>) -> T {
    let dir = tempfile::tempdir().unwrap();
    let hub = Arc::new(LiveHub::new());
    let clock = Arc::new(FakeClock::default());
    let runner = Arc::new(RecordingRunner::new(hub.clone()));
    let power = Arc::new(RecordingPower::default());
    let brightness = Arc::new(FakeBrightness::new(true, 50));
    let launcher = Arc::new(RecordingLauncher::default());
    let timers = Arc::new(Timers::new(clock.clone(), hub.clone(), Box::new(|_| {})));
    let d = Dispatcher::new(
        Arc::new(DeckStore::in_memory(single_page_deck(5, buttons))),
        Arc::new(deckstudio_core::input::RecordingBackend::default()),
        launcher.clone(),
        Arc::new(deckstudio_sound::SoundPlayer::new(Arc::new(
            FakeOut::default(),
        ))),
        Arc::new(deckstudio_sound::SoundStore::open(dir.path().join("s")).unwrap()),
        Arc::new(FakeObs::default()),
        Arc::new(deckstudio_audio::FakeAudio::new()),
        hub.clone(),
    )
    .with_runner(runner.clone())
    .with_power(power.clone())
    .with_brightness(brightness.clone())
    .with_timers(timers.clone())
    .with_clock(clock.clone());
    T {
        d,
        runner,
        power,
        brightness,
        launcher,
        timers,
        clock,
        hub,
        _dir: dir,
    }
}

fn tap(d: &Dispatcher, s: &mut DeviceSession, id: &str) -> Result<(), DispatchError> {
    d.press(s, None, id)?;
    d.release(s, None, id).map(|_| ())
}

fn cmd(program: &str, args: &[&str], confirmed: Option<String>) -> ActionDef {
    ActionDef::Command {
        program: program.into(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd: None,
        confirmed,
    }
}

fn hash(program: &str, args: &[&str]) -> String {
    let a: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    command_hash(program, &a, None)
}

fn power_btn() -> ButtonDef {
    button(
        "off",
        0,
        ButtonMode::Confirm,
        ActionDef::Power {
            op: PowerOp::Shutdown,
        },
    )
}

#[test]
fn unconfirmed_command_does_not_run() {
    let t = rig(vec![
        button("a", 0, ButtonMode::Tap, cmd("git", &["pull"], None)),
        button(
            "b",
            1,
            ButtonMode::Tap,
            cmd("git", &["pull"], Some("0".repeat(64))),
        ),
    ]);
    let mut s = DeviceSession::new("p");
    assert!(matches!(
        tap(&t.d, &mut s, "a"),
        Err(DispatchError::Command(_))
    ));
    assert!(matches!(
        tap(&t.d, &mut s, "b"),
        Err(DispatchError::Command(_))
    ));
    assert!(t.runner.calls().is_empty());
}

#[test]
fn confirmed_command_runs_with_separate_args() {
    let h = hash("git", &["commit", "-am", "WIP x"]);
    let t = rig(vec![button(
        "a",
        0,
        ButtonMode::Tap,
        cmd("git", &["commit", "-am", "WIP x"], Some(h)),
    )]);
    let mut s = DeviceSession::new("p");
    tap(&t.d, &mut s, "a").unwrap();
    let calls = t.runner.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].program, "git");
    assert_eq!(calls[0].args, vec!["commit", "-am", "WIP x"]);
}

#[test]
fn edited_command_needs_reconfirm() {
    // `confirmed` was computed for `git pull`; the arg was edited afterwards.
    let h = hash("git", &["pull"]);
    let t = rig(vec![button(
        "a",
        0,
        ButtonMode::Tap,
        cmd("git", &["pull", "--force"], Some(h)),
    )]);
    let mut s = DeviceSession::new("p");
    assert!(tap(&t.d, &mut s, "a").is_err());
    assert!(t.runner.calls().is_empty());
}

#[test]
fn command_running_marks_button_on() {
    let h = hash("make", &[]);
    let b = button("a", 0, ButtonMode::Tap, cmd("make", &[], Some(h)));
    let t = rig(vec![b.clone()]);
    let mut s = DeviceSession::new("p");
    assert!(!live_view(&b, &t.hub.snapshot()).on);
    tap(&t.d, &mut s, "a").unwrap();
    assert!(live_view(&b, &t.hub.snapshot()).on);
    t.runner.finish("a");
    assert!(!live_view(&b, &t.hub.snapshot()).on);
}

#[test]
fn power_short_press_does_nothing() {
    let t = rig(vec![power_btn()]);
    let mut s = DeviceSession::new("p");
    t.d.press(&mut s, None, "off").unwrap();
    t.clock.advance_ms(1_499);
    t.d.release(&mut s, None, "off").unwrap();
    assert!(t.power.calls().is_empty());
}

#[test]
fn power_cancel_does_nothing() {
    let t = rig(vec![power_btn()]);
    let mut s = DeviceSession::new("p");
    t.d.press(&mut s, None, "off").unwrap();
    t.clock.advance_ms(5_000);
    t.d.cancel(&mut s, None, "off");
    // A later stray release has no press behind it.
    t.d.release(&mut s, None, "off").unwrap();
    assert!(t.power.calls().is_empty());
    // And a new press starts a new measurement from zero.
    t.d.press(&mut s, None, "off").unwrap();
    t.d.release(&mut s, None, "off").unwrap();
    assert!(t.power.calls().is_empty());
}

#[test]
fn power_release_all_forgets_the_press() {
    let t = rig(vec![power_btn()]);
    let mut s = DeviceSession::new("p");
    t.d.press(&mut s, None, "off").unwrap();
    t.d.release_all(&mut s);
    t.clock.advance_ms(5_000);
    t.d.release(&mut s, None, "off").unwrap();
    assert!(t.power.calls().is_empty());
}

#[test]
fn power_long_press_runs() {
    let t = rig(vec![power_btn()]);
    let mut s = DeviceSession::new("p");
    t.d.press(&mut s, None, "off").unwrap();
    t.clock.advance_ms(1_500);
    t.d.release(&mut s, None, "off").unwrap();
    assert_eq!(t.power.calls(), vec![PowerOp::Shutdown]);
}

#[test]
fn brightness_steps_and_unsupported_marks_unavailable() {
    let up = button(
        "up",
        0,
        ButtonMode::Tap,
        ActionDef::Brightness {
            op: BrightnessOp::Up,
        },
    );
    let down = button(
        "down",
        1,
        ButtonMode::Tap,
        ActionDef::Brightness {
            op: BrightnessOp::Down,
        },
    );
    let t = rig(vec![up.clone(), down]);
    // Not probed yet / unsupported: the button is dark and a press does nothing.
    assert!(live_view(&up, &t.hub.snapshot()).unavailable);
    let mut s = DeviceSession::new("p");
    tap(&t.d, &mut s, "up").unwrap();
    assert!(t.brightness.steps().is_empty());
    t.hub.set_brightness_available(true);
    assert!(!live_view(&up, &t.hub.snapshot()).unavailable);
    tap(&t.d, &mut s, "up").unwrap();
    tap(&t.d, &mut s, "down").unwrap();
    assert_eq!(t.brightness.steps(), vec![true, false]);
}

#[test]
fn brightness_failure_is_reported_generically() {
    let b = button(
        "up",
        0,
        ButtonMode::Tap,
        ActionDef::Brightness {
            op: BrightnessOp::Up,
        },
    );
    let t = rig(vec![b]);
    t.hub.set_brightness_available(true);
    t.brightness.fail();
    let mut s = DeviceSession::new("p");
    assert!(matches!(
        tap(&t.d, &mut s, "up"),
        Err(DispatchError::Brightness(_))
    ));
}

#[test]
fn timer_button_toggles_and_shows_countdown() {
    let b = button("pomo", 0, ButtonMode::Tap, ActionDef::Timer { minutes: 25 });
    let t = rig(vec![b.clone()]);
    let mut s1 = DeviceSession::new("p");
    let mut s2 = DeviceSession::new("p");
    tap(&t.d, &mut s1, "pomo").unwrap();
    let v = live_view(&b, &t.hub.snapshot());
    assert!(v.on);
    assert_eq!(v.label.as_deref(), Some("25:00"));
    t.clock.advance_ms(61_000);
    t.timers.tick();
    // The second phone sees the same time and pressing there stops the one timer.
    assert_eq!(
        live_view(&b, &t.hub.snapshot()).label.as_deref(),
        Some("23:59")
    );
    tap(&t.d, &mut s2, "pomo").unwrap();
    let v = live_view(&b, &t.hub.snapshot());
    assert!(!v.on);
    assert_eq!(v.label, None);
}

#[test]
fn timer_flash_alternates_on_off() {
    let b = button("pomo", 0, ButtonMode::Tap, ActionDef::Timer { minutes: 1 });
    let t = rig(vec![b.clone()]);
    let mut s = DeviceSession::new("p");
    tap(&t.d, &mut s, "pomo").unwrap();
    t.clock.advance_ms(60_000);
    t.timers.tick(); // finished: flash 1
    let mut seen = Vec::new();
    for _ in 0..10 {
        seen.push(live_view(&b, &t.hub.snapshot()).on);
        t.timers.tick();
    }
    assert_eq!(
        seen,
        vec![
            true, false, true, false, true, false, true, false, true, false
        ]
    );
    assert!(!live_view(&b, &t.hub.snapshot()).on);
}

#[test]
fn monitor_tap_opens_the_task_manager() {
    let b = button(
        "cpu",
        0,
        ButtonMode::Tap,
        ActionDef::Monitor {
            metric: Metric::Cpu,
        },
    );
    let t = rig(vec![b]);
    let mut s = DeviceSession::new("p");
    tap(&t.d, &mut s, "cpu").unwrap();
    let expect = if cfg!(windows) {
        "taskmgr.exe"
    } else if cfg!(target_os = "macos") {
        "Activity Monitor.app"
    } else {
        "gnome-system-monitor"
    };
    assert_eq!(
        t.launcher.calls(),
        vec![LaunchCall::Launch {
            target: expect.into(),
            args: vec![]
        }]
    );
}

#[test]
fn power_outside_confirm_mode_is_refused() {
    let t = rig(vec![button(
        "off",
        0,
        ButtonMode::Tap,
        ActionDef::Power {
            op: PowerOp::Shutdown,
        },
    )]);
    let mut s = DeviceSession::new("p");
    assert!(matches!(
        tap(&t.d, &mut s, "off"),
        Err(DispatchError::Power(_))
    ));
    assert!(t.power.calls().is_empty());
}

#[test]
fn confirm_hold_uses_the_arrival_stamps() {
    // Press and release that arrived 300 ms apart, handled much later: no run.
    let t = rig(vec![power_btn()]);
    let mut s = DeviceSession::new("p");
    t.d.press_at(&mut s, None, "off", 1_000).unwrap();
    t.clock.advance_ms(5_000); // the session was busy
    t.d.release_at(&mut s, None, "off", 1_300).unwrap();
    assert!(t.power.calls().is_empty());
    t.d.press_at(&mut s, None, "off", 10_000).unwrap();
    t.d.release_at(&mut s, None, "off", 11_500).unwrap();
    assert_eq!(t.power.calls(), vec![PowerOp::Shutdown]);
}
