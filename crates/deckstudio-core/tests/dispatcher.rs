use std::sync::{Arc, Mutex};

use deckstudio_core::dispatcher::{DeviceSession, DispatchError, Dispatcher};
use deckstudio_core::input::{InputBackend, InputError, InputEvent, RecordingBackend};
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

/// Records events but fails `key_down` / `key_up` for chosen keys.
struct FailingBackend {
    fail_down: Option<Key>,
    fail_up: Option<Key>,
    events: Mutex<Vec<InputEvent>>,
}

impl FailingBackend {
    fn new(fail_down: Option<Key>, fail_up: Option<Key>) -> Arc<Self> {
        Arc::new(Self {
            fail_down,
            fail_up,
            events: Mutex::default(),
        })
    }
    fn events(&self) -> Vec<InputEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl InputBackend for FailingBackend {
    fn key_down(&self, key: Key) -> Result<(), InputError> {
        if self.fail_down == Some(key) {
            return Err(InputError::Unsupported(key));
        }
        self.events.lock().unwrap().push(Down(key));
        Ok(())
    }
    fn key_up(&self, key: Key) -> Result<(), InputError> {
        self.events.lock().unwrap().push(Up(key));
        if self.fail_up == Some(key) {
            return Err(InputError::Backend("up failed".into()));
        }
        Ok(())
    }
    fn type_text(&self, text: &str) -> Result<(), InputError> {
        self.events.lock().unwrap().push(Text(text.into()));
        Ok(())
    }
}

#[test]
fn tap_chord_failing_midway_releases_keys_already_down() {
    let b = FailingBackend::new(Some(Key::Char('c')), None);
    let d = Dispatcher::new(Arc::new(default_page()), b.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, "copy").unwrap();
    let err = d.release(&mut s, "copy").unwrap_err();
    assert!(matches!(
        err,
        DispatchError::Input(InputError::Unsupported(Key::Char('c')))
    ));
    assert_eq!(b.events(), vec![Down(Key::Ctrl), Up(Key::Ctrl)]);
}

#[test]
fn chord_release_continues_past_errors_and_returns_first() {
    let b = FailingBackend::new(None, Some(Key::Char('c')));
    let d = Dispatcher::new(Arc::new(default_page()), b.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, "copy").unwrap();
    let err = d.release(&mut s, "copy").unwrap_err();
    assert!(matches!(err, DispatchError::Input(InputError::Backend(_))));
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
fn release_all_releases_most_recent_chord_first() {
    let mk = |id: &str, slot: u16, chord: &str| ButtonConfig {
        id: id.into(),
        slot,
        label: id.into(),
        bg: "#000000".into(),
        fg: "#FFFFFF".into(),
        mode: ButtonMode::Hold,
        action: Action::Hotkey(parse_chord(chord).unwrap()),
    };
    let page = Page {
        id: "p".into(),
        rows: 1,
        cols: 2,
        buttons: vec![mk("a", 0, "f13"), mk("b", 1, "f14")],
    };
    let backend = Arc::new(RecordingBackend::default());
    let d = Dispatcher::new(Arc::new(page), backend.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, "a").unwrap();
    d.press(&mut s, "b").unwrap();
    d.release_all(&mut s);
    assert_eq!(
        backend.events(),
        vec![
            Down(Key::F(13)),
            Down(Key::F(14)),
            Up(Key::F(14)),
            Up(Key::F(13))
        ]
    );
}

#[test]
fn cancel_after_tap_press_runs_nothing() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, "copy").unwrap();
    d.cancel(&mut s, "copy");
    assert!(b.events().is_empty());
    d.release(&mut s, "copy").unwrap();
    assert!(b.events().is_empty());
}

#[test]
fn cancel_after_hold_press_releases_key() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, "ptt").unwrap();
    d.cancel(&mut s, "ptt");
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
    // A late release after the cancel must not release again.
    d.release(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
}

#[test]
fn cancel_unknown_or_idle_is_ignored() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.cancel(&mut s, "nope");
    d.cancel(&mut s, "copy");
    d.cancel(&mut s, "ptt");
    assert!(b.events().is_empty());
}

#[test]
fn cancel_hold_with_failing_key_up_does_not_panic() {
    let page = Page {
        id: "p".into(),
        rows: 1,
        cols: 1,
        buttons: vec![ButtonConfig {
            id: "h".into(),
            slot: 0,
            label: "h".into(),
            bg: "#000000".into(),
            fg: "#FFFFFF".into(),
            mode: ButtonMode::Hold,
            action: Action::Hotkey(parse_chord("ctrl+c").unwrap()),
        }],
    };
    let b = FailingBackend::new(None, Some(Key::Char('c')));
    let d = Dispatcher::new(Arc::new(page), b.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, "h").unwrap();
    d.cancel(&mut s, "h"); // key-up of `c` fails; Ctrl must still be released
    let expected = vec![
        Down(Key::Ctrl),
        Down(Key::Char('c')),
        Up(Key::Char('c')),
        Up(Key::Ctrl),
    ];
    assert_eq!(b.events(), expected);
    // Chord forgotten: neither release nor release_all re-sends anything.
    d.release(&mut s, "h").unwrap();
    d.release_all(&mut s);
    assert_eq!(b.events(), expected);
}
