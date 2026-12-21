//! macOS backend: `osascript -e` run directly (no shell).

use std::process::Command;
use std::sync::Mutex;

use crate::AudioError;

/// Input volume used to un-mute the mic when the earlier level is unknown.
const DEFAULT_MIC_LEVEL: u8 = 75;

pub(crate) struct Backend {
    /// Input volume before the mic was muted, so un-muting restores it.
    mic_level: Mutex<Option<u8>>,
}

impl Backend {
    pub(crate) fn new() -> Self {
        Self {
            mic_level: Mutex::new(None),
        }
    }

    pub(crate) fn volume(&self) -> Result<u8, AudioError> {
        parse_level(&osascript("output volume of (get volume settings)")?)
    }

    pub(crate) fn set_volume(&self, v: u8) -> Result<(), AudioError> {
        osascript(&format!("set volume output volume {}", v.min(100))).map(drop)
    }

    pub(crate) fn muted(&self) -> Result<bool, AudioError> {
        parse_bool(&osascript("output muted of (get volume settings)")?)
    }

    pub(crate) fn set_muted(&self, m: bool) -> Result<(), AudioError> {
        osascript(&format!("set volume output muted {m}")).map(drop)
    }

    fn input_volume(&self) -> Result<u8, AudioError> {
        parse_level(&osascript("input volume of (get volume settings)")?)
    }

    pub(crate) fn mic_muted(&self) -> Result<bool, AudioError> {
        Ok(self.input_volume()? == 0)
    }

    pub(crate) fn set_mic_muted(&self, m: bool) -> Result<(), AudioError> {
        let mut remembered = self.mic_level.lock().unwrap_or_else(|e| e.into_inner());
        let target = if m {
            let current = self.input_volume()?;
            if current > 0 {
                *remembered = Some(current);
            }
            0
        } else {
            remembered.unwrap_or(DEFAULT_MIC_LEVEL)
        };
        osascript(&format!("set volume input volume {target}"))?;
        if !m {
            *remembered = None;
        }
        Ok(())
    }
}

fn osascript(script: &str) -> Result<String, AudioError> {
    let out = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|e| AudioError::Backend(format!("cannot run osascript: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(AudioError::Backend(format!(
            "osascript failed: {}",
            err.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Strict 0..=100 integer. `missing value` (no such device) is `NoDevice`.
fn parse_level(s: &str) -> Result<u8, AudioError> {
    let s = s.trim();
    if s == "missing value" {
        return Err(AudioError::NoDevice);
    }
    match s.parse::<u8>() {
        Ok(v) if v <= 100 => Ok(v),
        _ => Err(AudioError::Backend(format!(
            "unexpected volume value {s:?}"
        ))),
    }
}

fn parse_bool(s: &str) -> Result<bool, AudioError> {
    match s.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        "missing value" => Err(AudioError::NoDevice),
        other => Err(AudioError::Backend(format!(
            "unexpected mute value {other:?}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_level_is_strict() {
        assert_eq!(parse_level("0"), Ok(0));
        assert_eq!(parse_level(" 42\n"), Ok(42));
        assert_eq!(parse_level("100"), Ok(100));
        assert_eq!(parse_level("missing value"), Err(AudioError::NoDevice));
        for bad in ["", "101", "-1", "4.5", "abc", "1 2", "+5x", "256"] {
            assert!(
                matches!(parse_level(bad), Err(AudioError::Backend(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn parse_bool_is_strict() {
        assert_eq!(parse_bool("true\n"), Ok(true));
        assert_eq!(parse_bool("false"), Ok(false));
        assert_eq!(parse_bool("missing value"), Err(AudioError::NoDevice));
        assert!(parse_bool("True").is_err());
        assert!(parse_bool("").is_err());
    }
}
