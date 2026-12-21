//! macOS backend: `osascript -e` run directly (no shell), with a timeout.

use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::{AudioError, AudioReadout};

/// Input volume used to un-mute the mic when the earlier level is unknown.
const DEFAULT_MIC_LEVEL: u8 = 75;
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(2);
const GET_SETTINGS: &str = "get volume settings";

type Runner = Box<dyn Fn(&str) -> Result<String, AudioError> + Send + Sync>;

pub(crate) struct Backend {
    run: Runner,
    /// Input volume before the mic was muted, so un-muting restores it.
    mic_level: Mutex<Option<u8>>,
}

/// One parse of `get volume settings`. `None` = `missing value` (the device
/// has no such control).
#[derive(Debug, PartialEq, Eq)]
struct Settings {
    output: Option<u8>,
    input: Option<u8>,
    muted: Option<bool>,
}

impl Backend {
    pub(crate) fn new() -> Self {
        Self::with_runner(Box::new(|script| osascript(script, SCRIPT_TIMEOUT)))
    }

    pub(crate) fn with_runner(run: Runner) -> Self {
        Self {
            run,
            mic_level: Mutex::new(None),
        }
    }

    fn settings(&self) -> Result<Settings, AudioError> {
        parse_settings(&(self.run)(GET_SETTINGS)?)
    }

    /// Everything from ONE `get volume settings` spawn.
    pub(crate) fn read_all(&self) -> AudioReadout {
        match self.settings() {
            Ok(s) => AudioReadout {
                speakers: match (s.output, s.muted) {
                    (Some(v), Some(m)) => Ok((v, m)),
                    _ => Err(AudioError::NoDevice),
                },
                mic_muted: s.input.map(|i| i == 0).ok_or(AudioError::NoDevice),
            },
            Err(e) => AudioReadout {
                speakers: Err(e.clone()),
                mic_muted: Err(e),
            },
        }
    }

    pub(crate) fn volume(&self) -> Result<u8, AudioError> {
        self.settings()?.output.ok_or(AudioError::NoDevice)
    }

    pub(crate) fn set_volume(&self, v: u8) -> Result<(), AudioError> {
        (self.run)(&format!("set volume output volume {}", v.min(100))).map(drop)
    }

    pub(crate) fn muted(&self) -> Result<bool, AudioError> {
        self.settings()?.muted.ok_or(AudioError::NoDevice)
    }

    pub(crate) fn set_muted(&self, m: bool) -> Result<(), AudioError> {
        (self.run)(&format!("set volume output muted {m}")).map(drop)
    }

    fn input_volume(&self) -> Result<u8, AudioError> {
        self.settings()?.input.ok_or(AudioError::NoDevice)
    }

    pub(crate) fn mic_muted(&self) -> Result<bool, AudioError> {
        Ok(self.input_volume()? == 0)
    }

    pub(crate) fn set_mic_muted(&self, m: bool) -> Result<(), AudioError> {
        let mut remembered = self.mic_level.lock().unwrap_or_else(|e| e.into_inner());
        let current = self.input_volume()?;
        let target = if m {
            if current == 0 {
                return Ok(()); // already muted; keep the remembered level
            }
            *remembered = Some(current);
            0
        } else {
            if current > 0 {
                // Already on (e.g. the user raised it by hand): leave it.
                *remembered = None;
                return Ok(());
            }
            remembered.unwrap_or(DEFAULT_MIC_LEVEL)
        };
        (self.run)(&format!("set volume input volume {target}"))?;
        if !m {
            *remembered = None;
        }
        Ok(())
    }
}

/// Runs one script; kills it and fails if it exceeds `timeout`.
fn osascript(script: &str, timeout: Duration) -> Result<String, AudioError> {
    let mut child = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AudioError::Backend(format!("cannot run osascript: {e}")))?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AudioError::Backend("timeout".into()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AudioError::Backend(format!("osascript wait failed: {e}")));
            }
        }
    };
    // The child has exited; its small output sits in the pipe buffers.
    let out = child
        .wait_with_output()
        .map_err(|e| AudioError::Backend(format!("osascript output: {e}")))?;
    if !status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(AudioError::Backend(format!(
            "osascript failed: {}",
            err.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Parses `output volume:50, input volume:75, alert volume:100, output
/// muted:false` strictly. Unknown keys are ignored; missing known keys,
/// bad numbers (not 0..=100) and bad booleans are errors.
fn parse_settings(s: &str) -> Result<Settings, AudioError> {
    let bad = |what: &str, v: &str| AudioError::Backend(format!("unexpected {what} {v:?}"));
    let (mut output, mut input, mut muted) = (None, None, None);
    for part in s.trim().split(',') {
        let Some((key, value)) = part.split_once(':') else {
            return Err(bad("settings entry", part));
        };
        let value = value.trim();
        match key.trim() {
            "output volume" => output = Some(parse_level(value).map_err(|_| bad("volume", value))?),
            "input volume" => input = Some(parse_level(value).map_err(|_| bad("volume", value))?),
            "output muted" => {
                muted = Some(parse_bool(value).map_err(|_| bad("mute value", value))?)
            }
            _ => {}
        }
    }
    let (Some(output), Some(input), Some(muted)) = (output, input, muted) else {
        return Err(AudioError::Backend(format!("incomplete settings {s:?}")));
    };
    Ok(Settings {
        output,
        input,
        muted,
    })
}

/// `Ok(None)` is `missing value`.
fn parse_level(s: &str) -> Result<Option<u8>, ()> {
    if s == "missing value" {
        return Ok(None);
    }
    match s.parse::<u8>() {
        Ok(v) if v <= 100 => Ok(Some(v)),
        _ => Err(()),
    }
}

fn parse_bool(s: &str) -> Result<Option<bool>, ()> {
    match s {
        "true" => Ok(Some(true)),
        "false" => Ok(Some(false)),
        "missing value" => Ok(None),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    type Fake = (Backend, Arc<Mutex<Vec<String>>>, Arc<Mutex<u8>>);

    #[test]
    fn parse_settings_reads_all_fields_once() {
        let s = parse_settings(
            "output volume:42, input volume:75, alert volume:100, output muted:false\n",
        )
        .unwrap();
        assert_eq!(
            s,
            Settings {
                output: Some(42),
                input: Some(75),
                muted: Some(false)
            }
        );
        let s = parse_settings("output volume:missing value, input volume:0, alert volume:100, output muted:missing value").unwrap();
        assert_eq!((s.output, s.input, s.muted), (None, Some(0), None));
    }

    #[test]
    fn parse_settings_is_strict() {
        for bad in [
            "",
            "garbage",
            "output volume:101, input volume:1, output muted:false",
            "output volume:-1, input volume:1, output muted:false",
            "output volume:4.5, input volume:1, output muted:false",
            "output volume:1, input volume:1, output muted:True",
            "output volume:1, input volume:1",
        ] {
            assert!(
                matches!(parse_settings(bad), Err(AudioError::Backend(_))),
                "{bad:?}"
            );
        }
    }

    /// Fake osascript: a state machine over the input volume; records scripts.
    fn fake(input: u8) -> Fake {
        let log = Arc::new(Mutex::new(Vec::new()));
        let level = Arc::new(Mutex::new(input));
        let (l, v) = (log.clone(), level.clone());
        let b = Backend::with_runner(Box::new(move |script| {
            l.lock().unwrap().push(script.to_string());
            if script == GET_SETTINGS {
                let i = *v.lock().unwrap();
                return Ok(format!(
                    "output volume:50, input volume:{i}, alert volume:100, output muted:false"
                ));
            }
            if let Some(n) = script.strip_prefix("set volume input volume ") {
                *v.lock().unwrap() = n.parse().unwrap();
            }
            Ok(String::new())
        }));
        (b, log, level)
    }

    fn sets(log: &Arc<Mutex<Vec<String>>>) -> usize {
        log.lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("set "))
            .count()
    }

    #[test]
    fn unmuting_an_unmuted_mic_changes_nothing() {
        let (b, log, level) = fake(40);
        b.set_mic_muted(false).unwrap();
        assert_eq!(*level.lock().unwrap(), 40);
        assert_eq!(sets(&log), 0);
        // A stale remembered value is cleared, not applied later.
        b.set_mic_muted(true).unwrap();
        *level.lock().unwrap() = 20; // user raised it by hand
        b.set_mic_muted(false).unwrap();
        assert_eq!(*level.lock().unwrap(), 20);
        b.set_mic_muted(true).unwrap();
        assert_eq!(*level.lock().unwrap(), 0);
        b.set_mic_muted(false).unwrap();
        assert_eq!(
            *level.lock().unwrap(),
            20,
            "restores the level before muting"
        );
    }

    #[test]
    fn mute_unmute_round_trip_and_default_level() {
        let (b, _, level) = fake(60);
        b.set_mic_muted(true).unwrap();
        assert!(b.mic_muted().unwrap());
        b.set_mic_muted(true).unwrap(); // idempotent, keeps remembered 60
        b.set_mic_muted(false).unwrap();
        assert_eq!(*level.lock().unwrap(), 60);
        let (b, _, level) = fake(0); // muted from the start, level unknown
        b.set_mic_muted(false).unwrap();
        assert_eq!(*level.lock().unwrap(), DEFAULT_MIC_LEVEL);
    }

    #[test]
    fn reads_use_one_settings_call() {
        let (b, log, _) = fake(10);
        assert_eq!(b.volume().unwrap(), 50);
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn read_all_uses_one_settings_call() {
        let (b, log, _) = fake(0);
        let r = b.read_all();
        assert_eq!(r.speakers, Ok((50, false)));
        assert_eq!(r.mic_muted, Ok(true));
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn slow_script_is_killed_at_timeout() {
        // `osascript` with a delay longer than the timeout.
        let start = Instant::now();
        let r = osascript("delay 5", Duration::from_millis(200));
        assert_eq!(r, Err(AudioError::Backend("timeout".into())));
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
