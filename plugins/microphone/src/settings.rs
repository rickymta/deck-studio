//! What the user chose, kept in `settings.json` in the folder DeckStudio gives to the plugin.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";
/// In percent.
const MAX_GAIN: u32 = 400;
/// Longer than any device id of Windows.
const MAX_ID: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Id of the output; `None` for the virtual cable that is found.
    // `deserialize_with`: it must be there, even when it is null.
    #[serde(deserialize_with = "Option::deserialize")]
    pub output: Option<String>,
    /// In percent.
    pub gain: u32,
    pub muted: bool,
    pub noise_suppression: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output: None,
            gain: 100,
            muted: false,
            noise_suppression: true,
        }
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        let id_fits = |id: &String| !id.is_empty() && id.len() <= MAX_ID;
        self.gain <= MAX_GAIN && self.output.as_ref().is_none_or(id_fits)
    }

    /// By what the sound is multiplied.
    pub fn factor(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.gain as f32 / 100.0
        }
    }

    /// The defaults when nothing was saved; also, with the reason, when the file is unusable.
    pub fn load(dir: &Path) -> (Self, Option<String>) {
        let read = match std::fs::read(dir.join(FILE)) {
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => return (Self::default(), Some(e.to_string())),
        };
        match serde_json::from_slice::<Self>(&read) {
            Ok(settings) if settings.valid() => (settings, None),
            Ok(_) => (Self::default(), Some("a value is out of range".to_owned())),
            Err(e) => (Self::default(), Some(e.to_string())),
        }
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let new = dir.join("settings.json.new");
        std::fs::write(&new, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(new, dir.join(FILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(dir.path()), (Settings::default(), None));
        let settings = Settings {
            output: Some("{0.0.0}.{1}".to_owned()),
            gain: 250,
            muted: true,
            noise_suppression: false,
        };
        settings.save(dir.path()).unwrap();
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), (settings, None));
    }

    #[test]
    fn a_broken_file_means_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        for broken in [
            "",
            "{}",
            r#"{"gain":100,"muted":false,"noiseSuppression":true}"#,
            r#"{"output":null,"gain":401,"muted":false,"noiseSuppression":true}"#,
            r#"{"output":"","gain":100,"muted":false,"noiseSuppression":true}"#,
        ] {
            std::fs::write(dir.path().join(FILE), broken).unwrap();
            let (settings, error) = Settings::load(dir.path());
            assert_eq!(settings, Settings::default());
            assert!(error.is_some(), "{broken}");
        }
    }
}
