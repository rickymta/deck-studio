//! Where the OBS password lives: the OS secret store (macOS Keychain, Windows Credential
//! Manager) through `keyring`, or a private file when there is none or it fails.
//!
//! Nothing here ever logs or returns the password.

use std::path::PathBuf;
use std::sync::Arc;

use deckstudio_core::obs_settings::{FileSecretStore, SecretStore};

/// `keyring` identifiers of the OBS password entry.
#[cfg(any(target_os = "macos", windows))]
const SERVICE: &str = "DeckStudio";
#[cfg(any(target_os = "macos", windows))]
const USER: &str = "obs";

/// The OBS password in the OS secret store.
#[cfg(any(target_os = "macos", windows))]
pub struct KeyringSecretStore {
    entry: keyring::Entry,
}

#[cfg(any(target_os = "macos", windows))]
impl KeyringSecretStore {
    /// Opens the entry. Fails only when `keyring` could not set up its store at all (the
    /// caller then uses the file); a read that fails later is an error for the caller.
    pub fn open() -> Result<Self, String> {
        if let Err(e) = keyring::Entry::store_status() {
            return Err(e.to_string());
        }
        let entry = keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())?;
        Ok(Self { entry })
    }
}

#[cfg(any(target_os = "macos", windows))]
impl SecretStore for KeyringSecretStore {
    fn get(&self) -> Result<Option<String>, String> {
        match self.entry.get_password() {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("cannot read the OBS password: {e}")),
        }
    }

    fn set(&self, password: Option<&str>) -> Result<(), String> {
        let result = match password {
            Some(p) => self.entry.set_password(p),
            None => self.entry.delete_credential(),
        };
        match result {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("cannot store the OBS password: {e}")),
        }
    }

    fn is_fallback(&self) -> bool {
        false
    }
}

/// The secret store to use: the OS one if it works, else `fallback_file` (0600), which the
/// UI flags through `is_fallback()`.
pub fn open_secret_store(fallback_file: PathBuf) -> Arc<dyn SecretStore> {
    #[cfg(any(target_os = "macos", windows))]
    let os_store: Result<Arc<dyn SecretStore>, String> =
        KeyringSecretStore::open().map(|s| Arc::new(s) as Arc<dyn SecretStore>);
    #[cfg(not(any(target_os = "macos", windows)))]
    let os_store: Result<Arc<dyn SecretStore>, String> =
        Err("no OS secret store on this platform".into());
    choose(os_store, fallback_file)
}

fn choose(
    os_store: Result<Arc<dyn SecretStore>, String>,
    fallback_file: PathBuf,
) -> Arc<dyn SecretStore> {
    match os_store {
        Ok(store) => store,
        Err(reason) => {
            tracing::warn!(
                "OS secret store unavailable ({reason}); the OBS password goes to a private file"
            );
            Arc::new(FileSecretStore::new(fallback_file))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_a_private_file_when_the_os_store_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("obs.secret");
        let store = choose(Err("platform error".into()), path.clone());
        assert!(store.is_fallback());
        assert_eq!(store.get().unwrap(), None);
        store.set(Some("pw")).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pw");
        assert_eq!(store.get().unwrap().as_deref(), Some("pw"));
        store.set(None).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn keeps_the_os_store_when_it_works() {
        struct Os;
        impl SecretStore for Os {
            fn get(&self) -> Result<Option<String>, String> {
                Ok(None)
            }
            fn set(&self, _: Option<&str>) -> Result<(), String> {
                Ok(())
            }
            fn is_fallback(&self) -> bool {
                false
            }
        }
        let store = choose(Ok(Arc::new(Os)), PathBuf::from("/nowhere/obs.secret"));
        assert!(!store.is_fallback());
    }
}
