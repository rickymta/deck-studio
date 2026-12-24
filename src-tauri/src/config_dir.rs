//! The folder the agent keeps all its files in.

use std::ffi::OsString;
use std::path::PathBuf;

/// Replaces the default folder, e.g. to run a second agent apart from the installed one.
const OVERRIDE: &str = "DECKSTUDIO_CONFIG_DIR";

/// `overridden` when it is set and not empty, else `<user config dir>/DeckStudio`.
fn resolve(overridden: Option<OsString>, user_config: Option<PathBuf>) -> Option<PathBuf> {
    match overridden {
        Some(dir) if !dir.is_empty() => Some(dir.into()),
        _ => user_config.map(|dir| dir.join("DeckStudio")),
    }
}

/// The configuration folder in use; `None` when the system names no user folder.
pub fn config_dir() -> Option<PathBuf> {
    resolve(std::env::var_os(OVERRIDE), dirs::config_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_override_replaces_the_whole_folder() {
        let user = Some(PathBuf::from("user"));
        assert_eq!(
            resolve(Some("elsewhere".into()), user),
            Some(PathBuf::from("elsewhere"))
        );
        assert_eq!(
            resolve(Some("elsewhere".into()), None),
            Some(PathBuf::from("elsewhere"))
        );
    }

    #[test]
    fn unset_or_empty_means_the_user_folder() {
        let user = PathBuf::from("user");
        for overridden in [None, Some(OsString::new())] {
            assert_eq!(
                resolve(overridden.clone(), Some(user.clone())),
                Some(user.join("DeckStudio"))
            );
            assert_eq!(resolve(overridden, None), None);
        }
    }
}
