use deckstudio_core::dashboard::{
    DashboardError, DashboardEvent, DashboardStore, SavedPlace, SlideSetting,
};
use deckstudio_core::devices::StoreError;
use deckstudio_core::protocol::SlideId;

fn place() -> SavedPlace {
    SavedPlace {
        name: "Hanoi".into(),
        country: "VN".into(),
        lat: 21.03,
        lon: 105.85,
        timezone: "Asia/Ho_Chi_Minh".into(),
    }
}

fn all(enabled: [bool; 3]) -> Vec<SlideSetting> {
    [SlideId::Details, SlideId::Deck, SlideId::Agenda]
        .into_iter()
        .zip(enabled)
        .map(|(id, enabled)| SlideSetting { id, enabled })
        .collect()
}

#[test]
fn defaults_have_three_slides_all_enabled_in_order() {
    let s = DashboardStore::in_memory();
    assert_eq!(s.slides(), all([true; 3]));
    assert_eq!(
        s.enabled_order(),
        vec![SlideId::Details, SlideId::Deck, SlideId::Agenda]
    );
    assert!(s.place().is_none());
    assert!(s.todos().is_empty());
}

#[test]
fn add_update_done_remove_todo_roundtrip_persists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboard.json");
    let s = DashboardStore::load_or_create(path.clone()).unwrap();
    s.set_place(Some(place())).unwrap();
    let a = s
        .add_todo("  Buy milk ", "2L", Some("2026-12-31".into()))
        .unwrap();
    let b = s.add_todo("Call", "", None).unwrap();
    assert_eq!(a.title, "Buy milk");
    assert_ne!(a.id, b.id);
    assert!(b.order > a.order);
    let a2 = s.update_todo(&a.id, "Buy bread", "1", None).unwrap();
    assert_eq!(a2.title, "Buy bread");
    assert_eq!(a2.due, None);
    s.set_done(&b.id, true).unwrap();
    s.remove_todo(&a.id).unwrap();

    let s2 = DashboardStore::load_or_create(path).unwrap();
    let todos = s2.todos();
    assert_eq!(todos.len(), 1);
    assert_eq!(todos[0].id, b.id);
    assert!(todos[0].done);
    assert_eq!(s2.place(), Some(place()));
}

#[test]
fn title_validation() {
    let s = DashboardStore::in_memory();
    assert!(matches!(
        s.add_todo("   ", "", None),
        Err(DashboardError::Invalid(_))
    ));
    assert!(matches!(
        s.add_todo(&"a".repeat(201), "", None),
        Err(DashboardError::Invalid(_))
    ));
    assert!(s.add_todo(&"a".repeat(200), "", None).is_ok());
    // 200 multi-byte chars are fine (chars, not bytes)
    assert!(s.add_todo(&"ệ".repeat(200), "", None).is_ok());
    assert!(matches!(
        s.add_todo("x", &"n".repeat(1001), None),
        Err(DashboardError::Invalid(_))
    ));
    assert!(s.add_todo("x", &"n".repeat(1000), None).is_ok());
    let t = s.todos()[0].clone();
    assert!(matches!(
        s.update_todo(&t.id, " ", "", None),
        Err(DashboardError::Invalid(_))
    ));
}

#[test]
fn due_must_be_yyyy_mm_dd() {
    let s = DashboardStore::in_memory();
    assert!(s.add_todo("a", "", Some("2026-12-31".into())).is_ok());
    assert!(s.add_todo("a", "", Some("2028-02-29".into())).is_ok());
    for bad in [
        "31/12",
        "2026-02-30",
        "2027-02-29",
        "2026-13-01",
        "2026-00-10",
        "2026-1-01",
        "2026-12-1",
        "",
        "2026-12-31 ",
        "+026-12-31",
        "2026/12/31",
    ] {
        assert!(
            matches!(
                s.add_todo("a", "", Some(bad.into())),
                Err(DashboardError::Invalid(_))
            ),
            "{bad:?} should be invalid"
        );
    }
}

#[test]
fn reorder_requires_exact_permutation() {
    let s = DashboardStore::in_memory();
    let a = s.add_todo("a", "", None).unwrap().id;
    let b = s.add_todo("b", "", None).unwrap().id;
    let c = s.add_todo("c", "", None).unwrap().id;
    s.reorder_todos(&[c.clone(), a.clone(), b.clone()]).unwrap();
    let ids: Vec<_> = s.todos().into_iter().map(|t| t.id).collect();
    assert_eq!(ids, vec![c.clone(), a.clone(), b.clone()]);
    assert!(matches!(
        s.reorder_todos(&[a.clone(), b.clone()]),
        Err(DashboardError::Invalid(_))
    ));
    assert!(matches!(
        s.reorder_todos(&[a.clone(), a.clone(), b.clone()]),
        Err(DashboardError::Invalid(_))
    ));
    assert!(matches!(
        s.reorder_todos(&[a, b, "zzz".into()]),
        Err(DashboardError::Invalid(_))
    ));
    let still: Vec<_> = s.todos().into_iter().map(|t| t.id).collect();
    assert_eq!(still, ids);
}

#[test]
fn cannot_disable_last_slide() {
    let s = DashboardStore::in_memory();
    assert!(matches!(
        s.set_slides(all([false; 3])),
        Err(DashboardError::Invalid(_))
    ));
    s.set_slides(all([false, false, true])).unwrap();
    assert_eq!(s.enabled_order(), vec![SlideId::Agenda]);
}

#[test]
fn set_slides_rejects_duplicates_or_missing() {
    let s = DashboardStore::in_memory();
    let mut dup = all([true; 3]);
    dup[1].id = SlideId::Details;
    assert!(matches!(s.set_slides(dup), Err(DashboardError::Invalid(_))));
    let mut missing = all([true; 3]);
    missing.pop();
    assert!(matches!(
        s.set_slides(missing),
        Err(DashboardError::Invalid(_))
    ));
    // reordering is allowed and reflected
    let mut reordered = all([true; 3]);
    reordered.reverse();
    s.set_slides(reordered).unwrap();
    assert_eq!(
        s.enabled_order(),
        vec![SlideId::Agenda, SlideId::Deck, SlideId::Details]
    );
}

#[test]
fn corrupt_file_is_reported_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboard.json");
    std::fs::write(&path, "{ not json").unwrap();
    let err = DashboardStore::load_or_create(path.clone())
        .err()
        .expect("must fail");
    assert!(matches!(err, StoreError::Corrupt { .. }));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");

    // valid JSON but all slides disabled is also corrupt
    let bad = r#"{"version":1,"place":null,"slides":[{"id":"details","enabled":false},{"id":"deck","enabled":false},{"id":"agenda","enabled":false}],"todos":[]}"#;
    std::fs::write(&path, bad).unwrap();
    assert!(matches!(
        DashboardStore::load_or_create(path.clone()),
        Err(StoreError::Corrupt { .. })
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
}

#[test]
fn missing_file_is_created_with_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("dashboard.json");
    let s = DashboardStore::load_or_create(path.clone()).unwrap();
    assert_eq!(s.slides(), all([true; 3]));
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["version"], 1);
    assert!(v["place"].is_null());
    assert_eq!(v["slides"].as_array().unwrap().len(), 3);
}

#[test]
fn mutations_emit_events() {
    let s = DashboardStore::in_memory();
    let mut rx = s.subscribe();
    s.set_place(Some(place())).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Place);
    s.set_slides(all([true, false, true])).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Slides);
    let t = s.add_todo("a", "", None).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Agenda);
    s.update_todo(&t.id, "b", "", None).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Agenda);
    s.set_done(&t.id, true).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Agenda);
    s.reorder_todos(std::slice::from_ref(&t.id)).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Agenda);
    s.remove_todo(&t.id).unwrap();
    assert_eq!(rx.try_recv().unwrap(), DashboardEvent::Agenda);
    // failed mutation emits nothing
    let _ = s.add_todo("", "", None);
    assert!(rx.try_recv().is_err());
}

#[test]
fn no_receivers_does_not_fail() {
    let s = DashboardStore::in_memory();
    s.add_todo("a", "", None).unwrap();
}

#[test]
fn unknown_id_is_not_found() {
    let s = DashboardStore::in_memory();
    assert!(matches!(
        s.update_todo("nope", "a", "", None),
        Err(DashboardError::NotFound)
    ));
    assert!(matches!(
        s.set_done("nope", true),
        Err(DashboardError::NotFound)
    ));
    assert!(matches!(
        s.remove_todo("nope"),
        Err(DashboardError::NotFound)
    ));
}

const OLD_FOUR: &str = r#"{"version":1,"place":null,"slides":[{"id":"overview","enabled":true},{"id":"agenda","enabled":false},{"id":"details","enabled":true},{"id":"deck","enabled":true}],"todos":[]}"#;

#[test]
fn old_four_slide_file_migrates_to_three_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboard.json");
    std::fs::write(&path, OLD_FOUR).unwrap();
    let s = DashboardStore::load_or_create(path.clone()).unwrap();
    assert_eq!(
        s.slides(),
        vec![
            SlideSetting {
                id: SlideId::Agenda,
                enabled: false
            },
            SlideSetting {
                id: SlideId::Details,
                enabled: true
            },
            SlideSetting {
                id: SlideId::Deck,
                enabled: true
            },
        ]
    );
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["slides"].as_array().unwrap().len(), 3);
    assert!(!std::fs::read_to_string(&path).unwrap().contains("overview"));
}

#[test]
fn old_file_with_only_overview_enabled_enables_details() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboard.json");
    let old = r#"{"version":1,"place":null,"slides":[{"id":"overview","enabled":true},{"id":"details","enabled":false},{"id":"deck","enabled":false},{"id":"agenda","enabled":false}],"todos":[]}"#;
    std::fs::write(&path, old).unwrap();
    let s = DashboardStore::load_or_create(path).unwrap();
    assert_eq!(s.enabled_order(), vec![SlideId::Details]);
    assert_eq!(s.slides().len(), 3);
}

#[test]
fn migration_appends_missing_id_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboard.json");
    let old = r#"{"version":1,"place":null,"slides":[{"id":"overview","enabled":true},{"id":"details","enabled":false},{"id":"deck","enabled":true}],"todos":[]}"#;
    std::fs::write(&path, old).unwrap();
    let s = DashboardStore::load_or_create(path).unwrap();
    assert_eq!(
        s.slides(),
        vec![
            SlideSetting {
                id: SlideId::Details,
                enabled: false
            },
            SlideSetting {
                id: SlideId::Deck,
                enabled: true
            },
            SlideSetting {
                id: SlideId::Agenda,
                enabled: true
            },
        ]
    );
}

#[cfg(unix)]
#[test]
fn migration_survives_unwritable_dir() {
    use std::os::unix::fs::PermissionsExt;
    struct Restore(std::path::PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dashboard.json");
    std::fs::write(&path, OLD_FOUR).unwrap();
    let _guard = Restore(dir.path().to_path_buf());
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o555)).unwrap();
    let s = DashboardStore::load_or_create(path.clone()).unwrap();
    assert_eq!(s.slides().len(), 3);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), OLD_FOUR);
}
