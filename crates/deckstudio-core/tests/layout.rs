use deckstudio_core::layout::{ButtonConfig, ButtonMode, LayoutError, default_page};
use deckstudio_core::protocol::ButtonView;

#[test]
fn default_page_is_valid() {
    let p = default_page();
    p.validate().unwrap();
    assert_eq!((p.id.as_str(), p.rows, p.cols), ("main", 3, 5));
    assert_eq!(p.button("ptt").unwrap().mode, ButtonMode::Hold);
}

#[test]
fn to_message_keeps_slots_and_hides_actions() {
    let p = default_page();
    let m = p.to_message();
    assert_eq!(m.buttons.len(), p.buttons.len());
    assert_eq!(
        m.buttons[5],
        ButtonView {
            id: "ptt".into(),
            slot: 5,
            label: "Talk".into(),
            face: deckstudio_core::protocol::FaceView::None,
            bg: "#B91C1C".into(),
            fg: "#FFFFFF".into(),
            mode: ButtonMode::Hold,
            on: false,
            unavailable: false,
        }
    );
    let v = serde_json::to_value(&m).unwrap();
    assert!(v["buttons"][0].get("action").is_none() && v["buttons"][5]["mode"] == "hold");
}

#[test]
fn validate_rejects_bad_pages() {
    let mut p = default_page();
    p.rows = 0;
    assert_eq!(p.validate(), Err(LayoutError::BadSize { rows: 0, cols: 5 }));

    let mut p = default_page();
    p.rows = 9;
    assert_eq!(p.validate(), Err(LayoutError::BadSize { rows: 9, cols: 5 }));

    let mut p = default_page();
    p.buttons[0].slot = 15;
    assert_eq!(
        p.validate(),
        Err(LayoutError::SlotOutOfRange { id: "copy".into() })
    );

    let mut p = default_page();
    let mut dup: ButtonConfig = p.button("copy").unwrap().clone();
    dup.slot = 10;
    p.buttons.push(dup);
    assert_eq!(
        p.validate(),
        Err(LayoutError::DuplicateId { id: "copy".into() })
    );

    let mut p = default_page();
    let mut dup = p.button("copy").unwrap().clone();
    dup.id = "x".into();
    dup.slot = 0;
    p.buttons.push(dup);
    assert_eq!(p.validate(), Err(LayoutError::DuplicateSlot { slot: 0 }));

    let mut p = default_page();
    p.buttons.iter_mut().find(|b| b.id == "hello").unwrap().mode = ButtonMode::Hold;
    assert_eq!(
        p.validate(),
        Err(LayoutError::HoldNeedsHotkey { id: "hello".into() })
    );
}
