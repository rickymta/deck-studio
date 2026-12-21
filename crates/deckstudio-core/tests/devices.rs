use deckstudio_core::crypto::b64d;
use deckstudio_core::devices::{DeviceStore, PairedDevice, StoreError};

fn dev(id: &str, token_byte: u8, paired_at: u64) -> PairedDevice {
    PairedDevice {
        device_id: id.into(),
        name: format!("phone-{id}"),
        token: [token_byte; 32],
        paired_at,
        last_seen: None,
    }
}

#[test]
fn creates_file_with_agent_id_on_first_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/DeckStudio/devices.json");
    let store = DeviceStore::load_or_create(path.clone()).unwrap();
    assert!(path.exists());
    assert_eq!(b64d(&store.agent_id()).unwrap().len(), 16);
    let again = DeviceStore::load_or_create(path).unwrap();
    assert_eq!(again.agent_id(), store.agent_id());
}

#[test]
fn upsert_get_remove_roundtrip_persists_across_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("devices.json");
    let store = DeviceStore::load_or_create(path.clone()).unwrap();
    store.upsert(dev("b", 2, 200)).unwrap();
    store.upsert(dev("a", 1, 100)).unwrap();
    assert_eq!(store.get("a").unwrap().token, [1; 32]);
    assert!(store.get("zzz").is_none());

    let reloaded = DeviceStore::load_or_create(path.clone()).unwrap();
    let ids: Vec<_> = reloaded.list().into_iter().map(|d| d.device_id).collect();
    assert_eq!(ids, ["a", "b"]);

    assert!(reloaded.remove("a").unwrap());
    assert!(!reloaded.remove("a").unwrap());
    reloaded.touch("b", 999).unwrap();
    let again = DeviceStore::load_or_create(path).unwrap();
    assert!(again.get("a").is_none());
    assert_eq!(again.get("b").unwrap().last_seen, Some(999));
}

#[test]
fn repairing_same_device_replaces_token() {
    let store = DeviceStore::in_memory();
    store.upsert(dev("a", 1, 100)).unwrap();
    store.upsert(dev("a", 9, 300)).unwrap();
    assert_eq!(store.list().len(), 1);
    assert_eq!(store.get("a").unwrap().token, [9; 32]);
}

#[test]
fn corrupt_file_is_reported_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("devices.json");
    std::fs::write(&path, "{oops").unwrap();
    let err = DeviceStore::load_or_create(path.clone()).err().unwrap();
    assert!(matches!(err, StoreError::Corrupt { .. }));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{oops");
}

#[cfg(unix)]
#[test]
fn save_failure_keeps_memory_unchanged() {
    use std::os::unix::fs::PermissionsExt;

    struct Restore(std::path::PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("devices.json");
    let store = DeviceStore::load_or_create(path).unwrap();
    let _restore = Restore(dir.path().to_path_buf());
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    // Probe while the directory is still read-only; root ignores permissions, so skip then.
    if std::fs::File::create(dir.path().join("probe")).is_ok() {
        eprintln!("skipped: directory permissions are not enforced (root?)");
        return;
    }
    let res = store.upsert(dev("a", 1, 100));
    assert!(matches!(res, Err(StoreError::Io { .. })), "got {res:?}");
    assert!(store.get("a").is_none());
}

#[cfg(unix)]
#[test]
fn file_mode_is_0600() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("devices.json");
    let store = DeviceStore::load_or_create(path.clone()).unwrap();
    store.upsert(dev("a", 1, 100)).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn debug_output_never_contains_the_token() {
    let device = deckstudio_core::devices::PairedDevice {
        device_id: "dev-x".into(),
        name: "Phone".into(),
        token: [0xCD; 32],
        paired_at: 1,
        last_seen: None,
    };
    let text = format!("{device:?} {:#?}", vec![device.clone()]);
    assert!(!text.contains("205"), "token bytes leaked: {text}");
    assert!(!text.contains("cd"), "token hex leaked: {text}");
    assert!(text.contains("redacted"));
    assert!(text.contains("dev-x") && text.contains("Phone"));
}
