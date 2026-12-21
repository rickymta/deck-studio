use deckstudio_core::deck::{ActionDef, DeckConfig, DeckError, current_os, default_deck};
use deckstudio_core::deck_store::{DeckSaveError, DeckStore};
use deckstudio_core::devices::StoreError;

fn edited() -> DeckConfig {
    let mut d = default_deck(current_os());
    d.pages[0].buttons[0].label = "Edited".into();
    d
}

#[test]
fn creates_default_on_first_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("deck.json");
    let store = DeckStore::load_or_create(path.clone()).unwrap();
    assert_eq!(store.get(), default_deck(current_os()));
    let on_disk: DeckConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(on_disk, default_deck(current_os()));
}

#[test]
fn save_invalid_is_rejected_and_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.json");
    let store = DeckStore::load_or_create(path.clone()).unwrap();
    let before_disk = std::fs::read(&path).unwrap();
    let mut bad = edited();
    bad.pages[0].buttons[0].action = ActionDef::Url {
        url: "javascript:alert(1)".into(),
    };
    let mut rx = store.subscribe();
    let err = store.save(bad).unwrap_err();
    assert!(matches!(
        err,
        DeckSaveError::Invalid(DeckError::BadUrl { .. })
    ));
    assert_eq!(store.get(), default_deck(current_os()));
    assert_eq!(std::fs::read(&path).unwrap(), before_disk);
    assert!(rx.try_recv().is_err());
}

#[test]
fn save_persists_and_emits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.json");
    let store = DeckStore::load_or_create(path.clone()).unwrap();
    let mut rx = store.subscribe();
    store.save(edited()).unwrap();
    assert_eq!(store.get(), edited());
    assert!(rx.try_recv().is_ok());
    drop(store);
    let reopened = DeckStore::load_or_create(path).unwrap();
    assert_eq!(reopened.get(), edited());
}

#[test]
fn save_without_subscribers_is_fine_and_in_memory_works() {
    let store = DeckStore::in_memory(default_deck(current_os()));
    store.save(edited()).unwrap();
    assert_eq!(store.get(), edited());
}

#[test]
fn corrupt_file_is_reported_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.json");
    std::fs::write(&path, b"{ not json").unwrap();
    let err = DeckStore::load_or_create(path.clone()).err().unwrap();
    assert!(matches!(err, StoreError::Corrupt { .. }));
    assert_eq!(std::fs::read(&path).unwrap(), b"{ not json");
}

#[test]
fn invalid_but_parseable_file_is_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.json");
    let mut d = default_deck(current_os());
    d.home = "nope".into();
    let text = serde_json::to_vec(&d).unwrap();
    std::fs::write(&path, &text).unwrap();
    let err = DeckStore::load_or_create(path.clone()).err().unwrap();
    assert!(matches!(err, StoreError::Corrupt { .. }));
    assert_eq!(std::fs::read(&path).unwrap(), text);
}

#[test]
fn non_utf8_file_is_corrupt_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.json");
    let junk = vec![0xFF, 0xFE, 0x00, 0x80];
    std::fs::write(&path, &junk).unwrap();
    let err = DeckStore::load_or_create(path.clone()).err().unwrap();
    assert!(matches!(err, StoreError::Corrupt { .. }), "{err:?}");
    assert_eq!(std::fs::read(&path).unwrap(), junk);
}

#[test]
fn save_write_failure_keeps_old_deck_and_emits_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.json");
    let store = DeckStore::load_or_create(path.clone()).unwrap();
    let before = std::fs::read(&path).unwrap();
    // A directory squatting on the temp file name makes the atomic write fail.
    std::fs::create_dir(dir.path().join("deck.json.tmp")).unwrap();
    let mut rx = store.subscribe();
    let err = store.save(edited()).unwrap_err();
    assert!(
        matches!(err, DeckSaveError::Store(StoreError::Io { .. })),
        "{err:?}"
    );
    assert_eq!(store.get(), default_deck(current_os()));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(rx.try_recv().is_err());
}
