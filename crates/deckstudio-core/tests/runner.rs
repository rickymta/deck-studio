use std::sync::Arc;
use std::time::{Duration, Instant};

use deckstudio_core::live::LiveHub;
use deckstudio_core::runner::{
    BrightnessControl, CommandRunner, HostOs, ProcessRunner, parse_brightness, power_argv,
};

/// The `argv_echo` example, built into `<target>/<profile>/examples` (cargo test builds
/// examples); found by walking up from this test binary, wherever cargo put it.
fn helper() -> String {
    let name = format!("argv_echo{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|d| d.join("examples").join(&name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("example `argv_echo` not built (looked above {exe:?})"))
        .to_string_lossy()
        .into_owned()
}

fn wait_output(r: &ProcessRunner, id: &str) -> (i32, Vec<String>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(out) = r.last_output(id) {
            return out;
        }
        assert!(Instant::now() < deadline, "command did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn command_args_are_passed_verbatim_without_shell() {
    let hub = Arc::new(LiveHub::new());
    let r = ProcessRunner::new(hub);
    let args: Vec<String> = [
        "two words",
        "quote\"inside",
        "a & b",
        "x | y",
        "; echo pwned",
        "$HOME `id`",
        "xin chào — 日本語 🚀",
        "",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    r.start("b", &helper(), &args, None).unwrap();
    let (code, lines) = wait_output(&r, "b");
    assert_eq!(code, 0);
    assert_eq!(lines.len(), 1);
    let echoed: Vec<String> = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(echoed, args);
}

#[test]
fn command_running_flag_is_set_and_cleared_in_the_hub() {
    let hub = Arc::new(LiveHub::new());
    let r = ProcessRunner::new(hub.clone()).with_timeout(Duration::from_millis(300));
    r.start("b", &helper(), &["--sleep".into()], None).unwrap();
    assert!(hub.snapshot().running.contains("b"));
    // A second press while it runs does nothing (no second process).
    r.start("b", &helper(), &["--sleep".into()], None).unwrap();
    let (code, _) = wait_output(&r, "b");
    assert_ne!(code, 0);
    assert!(!hub.snapshot().running.contains("b"));
}

#[test]
fn command_timeout_kills() {
    let hub = Arc::new(LiveHub::new());
    let r = ProcessRunner::new(hub.clone()).with_timeout(Duration::from_millis(200));
    let t = Instant::now();
    r.start("b", &helper(), &["--sleep".into()], None).unwrap();
    let (code, _) = wait_output(&r, "b");
    assert!(t.elapsed() < Duration::from_secs(10), "was not killed");
    assert_ne!(code, 0);
    assert!(hub.snapshot().running.is_empty());
}

#[test]
fn command_keeps_exit_code_and_output() {
    let hub = Arc::new(LiveHub::new());
    let r = ProcessRunner::new(hub);
    r.start("b", &helper(), &["--exit".into(), "3".into()], None)
        .unwrap();
    assert_eq!(wait_output(&r, "b"), (3, vec!["about to exit".to_owned()]));
}

#[test]
fn a_huge_single_line_is_cut_at_4096_bytes() {
    let r = ProcessRunner::new(Arc::new(LiveHub::new()));
    r.start("b", &helper(), &["--long".into(), "1000000".into()], None)
        .unwrap();
    let (code, lines) = wait_output(&r, "b");
    assert_eq!(code, 0);
    assert_eq!(lines, vec!["x".repeat(4096), "tail".to_owned()]);
}

#[test]
fn command_start_failure_is_an_error_and_not_running() {
    let hub = Arc::new(LiveHub::new());
    let r = ProcessRunner::new(hub.clone());
    let err = r.start("b", "/no/such/program-xyz", &[], None).unwrap_err();
    assert!(!err.is_empty());
    assert!(hub.snapshot().running.is_empty());
}

#[test]
fn power_argv_is_fixed_per_os() {
    use deckstudio_core::deck::PowerOp::*;
    let (p, a) = power_argv(HostOs::Windows, Restart).unwrap();
    assert_eq!((p, a), ("shutdown", vec!["/r", "/t", "0"]));
    let (_, a) = power_argv(HostOs::Windows, Shutdown).unwrap();
    assert_eq!(a, vec!["/s", "/t", "0"]);
    let (p, a) = power_argv(HostOs::Windows, Sleep).unwrap();
    assert_eq!(
        (p, a),
        (
            "rundll32.exe",
            vec!["powrprof.dll,SetSuspendState", "0,1,0"]
        )
    );
    let (p, a) = power_argv(HostOs::MacOs, Sleep).unwrap();
    assert_eq!((p, a), ("pmset", vec!["sleepnow"]));
    let (p, a) = power_argv(HostOs::MacOs, Shutdown).unwrap();
    assert_eq!(p, "osascript");
    assert_eq!(a, vec!["-e", "tell app \"System Events\" to shut down"]);
    assert!(power_argv(HostOs::Other, Sleep).is_none());
}

#[test]
fn brightness_output_is_parsed_strictly() {
    assert_eq!(parse_brightness("70\r\n"), Ok(70));
    assert_eq!(parse_brightness("0"), Ok(0));
    assert_eq!(parse_brightness("100"), Ok(100));
    for bad in ["", "101", "-1", "7x", "70 80", "abc", "70\n80"] {
        assert!(parse_brightness(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn unsupported_brightness_is_not_available() {
    let b = deckstudio_core::runner::NoBrightness;
    assert!(!b.probe());
    assert!(b.step(true).is_err());
}
