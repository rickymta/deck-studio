use std::cell::Cell;

use deckstudio_core::dashboard::SlideSetting;
use deckstudio_core::devices::StoreError;
use deckstudio_core::panel::{PanelConfig, PanelError, panel_from_slides};
use deckstudio_core::panel_store::{PanelSaveError, PanelStore};
use deckstudio_core::protocol::SlideId;

fn first_panel() -> PanelConfig {
    let slides = [SlideId::Details, SlideId::Deck, SlideId::Agenda]
        .map(|id| SlideSetting { id, enabled: true });
    panel_from_slides(&slides)
}

fn edited() -> PanelConfig {
    let mut p = first_panel();
    p.pages[0].name = "Edited".into();
    p
}

/// The second widget of the first page moved onto the first one.
fn overlapping() -> PanelConfig {
    let mut p = first_panel();
    let widgets = &mut p.pages[0].widgets;
    (widgets[1].x, widgets[1].y) = (widgets[0].x, widgets[0].y);
    p
}

fn must_not_run() -> PanelConfig {
    panic!("first_run must not be called when the file exists")
}

#[test]
fn missing_file_is_created_from_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("panel.json");
    let calls = Cell::new(0);
    let store = PanelStore::load_or_create(path.clone(), || {
        calls.set(calls.get() + 1);
        first_panel()
    })
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(store.get(), first_panel());
    let on_disk: PanelConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(on_disk, first_panel());
    drop(store);
    let reopened = PanelStore::load_or_create(path, must_not_run).unwrap();
    assert_eq!(reopened.get(), first_panel());
}

#[test]
fn invalid_first_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    let err = PanelStore::load_or_create(path.clone(), overlapping)
        .err()
        .unwrap();
    assert!(matches!(err, StoreError::Corrupt { .. }), "{err:?}");
    assert!(!path.exists());
}

#[test]
fn corrupt_file_is_reported_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    let bad = overlapping();
    let text = serde_json::to_vec(&bad).unwrap();
    std::fs::write(&path, &text).unwrap();
    let err = PanelStore::load_or_create(path.clone(), must_not_run)
        .err()
        .unwrap();
    let StoreError::Corrupt { reason, .. } = err else {
        panic!("{err:?}");
    };
    assert!(reason.contains(&bad.pages[0].id), "{reason}");
    assert!(reason.contains(&bad.pages[0].widgets[1].id), "{reason}");
    assert_eq!(std::fs::read(&path).unwrap(), text);
}

#[test]
fn not_json_is_corrupt_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    for junk in [&b"{ not json"[..], &[0xFF, 0xFE, 0x00, 0x80]] {
        std::fs::write(&path, junk).unwrap();
        let err = PanelStore::load_or_create(path.clone(), must_not_run)
            .err()
            .unwrap();
        assert!(matches!(err, StoreError::Corrupt { .. }), "{err:?}");
        assert_eq!(std::fs::read(&path).unwrap(), junk);
    }
}

#[test]
fn save_rejects_invalid_and_keeps_file_and_memory() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    let store = PanelStore::load_or_create(path.clone(), first_panel).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut rx = store.subscribe();
    let err = store.save(overlapping()).unwrap_err();
    assert!(
        matches!(err, PanelSaveError::Invalid(PanelError::Overlap { .. })),
        "{err:?}"
    );
    assert_eq!(store.get(), first_panel());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(rx.try_recv().is_err());
}

#[test]
fn save_write_failure_keeps_memory_and_emits_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    let store = PanelStore::load_or_create(path.clone(), first_panel).unwrap();
    // A directory squatting on the temp file name makes the atomic write fail.
    std::fs::create_dir(dir.path().join("panel.json.tmp")).unwrap();
    let mut rx = store.subscribe();
    let err = store.save(edited()).unwrap_err();
    assert!(
        matches!(err, PanelSaveError::Store(StoreError::Io { .. })),
        "{err:?}"
    );
    assert_eq!(store.get(), first_panel());
    assert!(rx.try_recv().is_err());
}

#[test]
fn save_notifies_subscribers_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panel.json");
    let store = PanelStore::load_or_create(path.clone(), first_panel).unwrap();
    let mut rx = store.subscribe();
    store.save(edited()).unwrap();
    assert!(rx.try_recv().is_ok());
    assert!(rx.try_recv().is_err());
    assert_eq!(store.get(), edited());
    drop(store);
    let reopened = PanelStore::load_or_create(path, must_not_run).unwrap();
    assert_eq!(reopened.get(), edited());
}

#[test]
fn uses_only_counts_enabled_pages() {
    // Home (enabled) holds `media`; only the deck page holds `deck`.
    let mut panel = first_panel();
    for page in &mut panel.pages {
        page.enabled = page.id != "deck";
    }
    let store = PanelStore::in_memory(panel);
    assert!(store.uses("media"));
    assert!(!store.uses("deck"));
    assert!(!store.uses("processes"));
    store.save(first_panel()).unwrap();
    assert!(store.uses("deck"));
}
