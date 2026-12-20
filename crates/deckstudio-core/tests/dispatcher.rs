use std::sync::Arc;

use deckstudio_core::dispatcher::{DeviceSession, DispatchError, Dispatcher};
use deckstudio_core::input::{InputEvent, RecordingBackend};
use deckstudio_core::keys::{Key, parse_chord};
use deckstudio_core::layout::{Action, ButtonConfig, ButtonMode, Page, default_page};

use InputEvent::*;

fn setup() -> (Dispatcher, Arc<RecordingBackend>) {
    let backend = Arc::new(RecordingBackend::default());
    let d = Dispatcher::new(Arc::new(default_page()), backend.clone());
    (d, backend)
}

#[test]
fn dispatcher_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Dispatcher>();
}

#[test]
fn tap_hotkey_fires_on_release_only() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, "copy").unwrap();
    assert!(b.events().is_empty());
    d.release(&mut s, "copy").unwrap();
    assert_eq!(
        b.events(),
        vec![
            Down(Key::Ctrl),
            Down(Key::Char('c')),
            Up(Key::Char('c')),
            Up(Key::Ctrl)
        ]
    );
}

#[test]
fn tap_text_types_exact_unicode() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, "hello").unwrap();
    d.release(&mut s, "hello").unwrap();
    assert_eq!(b.events(), vec![Text("Xin chào từ DeckStudio".into())]);
}

#[test]
fn hold_keeps_key_down_until_release() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13))]);
    d.release(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
}

#[test]
fn hold_chord_releases_in_reverse_order() {
    let page = Page {
        id: "p".into(),
        rows: 1,
        cols: 1,
        buttons: vec![ButtonConfig {
            id: "mute".into(),
            slot: 0,
            label: "Mute".into(),
            bg: "#000000".into(),
            fg: "#FFFFFF".into(),
            mode: ButtonMode::Hold,
            action: Action::Hotkey(parse_chord("ctrl+shift+m").unwrap()),
        }],
    };
    let backend = Arc::new(RecordingBackend::default());
    let d = Dispatcher::new(Arc::new(page), backend.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, "mute").unwrap();
    assert_eq!(
        backend.events(),
        vec![Down(Key::Ctrl), Down(Key::Shift), Down(Key::Char('m'))]
    );
    d.release(&mut s, "mute").unwrap();
    assert_eq!(
        backend.events(),
        vec![
            Down(Key::Ctrl),
            Down(Key::Shift),
            Down(Key::Char('m')),
            Up(Key::Char('m')),
            Up(Key::Shift),
            Up(Key::Ctrl)
        ]
    );
}

#[test]
fn stray_and_repeated_events_are_ignored() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.release(&mut s, "copy").unwrap();
    d.press(&mut s, "ptt").unwrap();
    d.press(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13))]);
}

#[test]
fn unknown_button_is_an_error() {
    let (d, _) = setup();
    let mut s = DeviceSession::default();
    assert!(
        matches!(d.press(&mut s, "nope"), Err(DispatchError::UnknownButton(id)) if id == "nope")
    );
    assert!(
        matches!(d.release(&mut s, "nope"), Err(DispatchError::UnknownButton(id)) if id == "nope")
    );
}

#[test]
fn release_all_lets_go_of_held_keys() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, "ptt").unwrap();
    d.press(&mut s, "copy").unwrap();
    d.release_all(&mut s);
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
    d.release(&mut s, "ptt").unwrap();
    assert_eq!(b.events().len(), 2);
}

#[test]
fn rapid_taps_keep_order() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    for _ in 0..20 {
        d.press(&mut s, "undo").unwrap();
        d.release(&mut s, "undo").unwrap();
    }
    assert_eq!(b.events().len(), 80);
    assert!(b.events().chunks(4).all(|c| c
        == [
            Down(Key::Ctrl),
            Down(Key::Char('z')),
            Up(Key::Char('z')),
            Up(Key::Ctrl)
        ]));
}
