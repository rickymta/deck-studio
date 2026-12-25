//! What the user chose, kept in `settings.json` in the folder DeckStudio gives to the plugin.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Facing {
    Back,
    Front,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub facing: Facing,
    pub mirror: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            fps: 30,
            bitrate: 4_000_000,
            facing: Facing::Back,
            mirror: false,
        }
    }
}

impl Settings {
    /// Whether a phone can be asked for this. The camera itself gives 30 pictures per second.
    pub fn valid(&self) -> bool {
        let even = |n: u32| n.is_multiple_of(2);
        (320..=1920).contains(&self.width)
            && (240..=1080).contains(&self.height)
            && even(self.width)
            && even(self.height)
            && (5..=30).contains(&self.fps)
            && (250_000..=20_000_000).contains(&self.bitrate)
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
            width: 1920,
            height: 1080,
            facing: Facing::Front,
            mirror: true,
            ..Settings::default()
        };
        settings.save(dir.path()).unwrap();
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), (settings, None));
    }

    #[test]
    fn a_broken_file_means_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        for broken in ["", "{}", r#"{"width":1}"#] {
            std::fs::write(dir.path().join(FILE), broken).unwrap();
            let (settings, error) = Settings::load(dir.path());
            assert_eq!(settings, Settings::default());
            assert!(error.is_some(), "{broken}");
        }
    }

    #[test]
    fn limits() {
        let ok = Settings::default();
        assert!(ok.valid());
        for bad in [
            Settings {
                width: 1281,
                ..ok.clone()
            },
            Settings {
                width: 4000,
                ..ok.clone()
            },
            Settings {
                height: 0,
                ..ok.clone()
            },
            Settings {
                fps: 0,
                ..ok.clone()
            },
            Settings {
                bitrate: u32::MAX,
                ..ok.clone()
            },
        ] {
            assert!(!bad.valid(), "{bad:?}");
        }
    }
}
