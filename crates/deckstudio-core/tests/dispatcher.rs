mod support;

use std::sync::{Arc, Mutex};

use deckstudio_core::deck::MediaKey;
use deckstudio_core::dispatcher::{DeviceSession, DispatchError, Dispatcher, Nav};
use deckstudio_core::input::{InputBackend, InputError, InputEvent, RecordingBackend};
use deckstudio_core::keys::Key;
use deckstudio_core::protocol::ButtonMode;
use support::rig::{Rig, button, dispatcher_with, hotkey, single_page_deck};

use InputEvent::*;

fn deck_windows() -> deckstudio_core::deck::DeckConfig {
    deckstudio_core::deck::default_deck(deckstudio_core::deck::TargetOs::Windows)
}

fn setup() -> (Dispatcher, Arc<RecordingBackend>) {
    let Rig {
        dispatcher,
        backend,
        ..
    } = Rig::default_windows();
    (dispatcher, backend)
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
    d.press(&mut s, None, "copy").unwrap();
    assert!(b.events().is_empty());
    d.release(&mut s, None, "copy").unwrap();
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
    d.press(&mut s, None, "hello").unwrap();
    d.release(&mut s, None, "hello").unwrap();
    assert_eq!(b.events(), vec![Text("Xin chào từ DeckStudio".into())]);
}

#[test]
fn hold_keeps_key_down_until_release() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13))]);
    d.release(&mut s, None, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
}

#[test]
fn hold_chord_releases_in_reverse_order() {
    let deck = single_page_deck(
        1,
        vec![button("mute", 0, ButtonMode::Hold, hotkey("ctrl+shift+m"))],
    );
    let backend = Arc::new(RecordingBackend::default());
    let d = dispatcher_with(deck, backend.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "mute").unwrap();
    assert_eq!(
        backend.events(),
        vec![Down(Key::Ctrl), Down(Key::Shift), Down(Key::Char('m'))]
    );
    d.release(&mut s, None, "mute").unwrap();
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
    d.release(&mut s, None, "copy").unwrap();
    d.press(&mut s, None, "ptt").unwrap();
    d.press(&mut s, None, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13))]);
}

#[test]
fn unknown_button_is_an_error() {
    let (d, _) = setup();
    let mut s = DeviceSession::default();
    assert!(
        matches!(d.press(&mut s, None, "nope"), Err(DispatchError::UnknownButton(id)) if id == "nope")
    );
    assert!(
        matches!(d.release(&mut s, None, "nope"), Err(DispatchError::UnknownButton(id)) if id == "nope")
    );
}

#[test]
fn release_all_lets_go_of_held_keys() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "ptt").unwrap();
    d.press(&mut s, None, "copy").unwrap();
    d.release_all(&mut s);
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
    d.release(&mut s, None, "ptt").unwrap();
    assert_eq!(b.events().len(), 2);
}

#[test]
fn rapid_taps_keep_order() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    for _ in 0..20 {
        d.press(&mut s, None, "undo").unwrap();
        d.release(&mut s, None, "undo").unwrap();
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
    fn media(&self, key: MediaKey) -> Result<(), InputError> {
        Err(InputError::MediaUnsupported(key))
    }
}

#[test]
fn tap_chord_failing_midway_releases_keys_already_down() {
    let b = FailingBackend::new(Some(Key::Char('c')), None);
    let d = dispatcher_with(deck_windows(), b.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "copy").unwrap();
    let err = d.release(&mut s, None, "copy").unwrap_err();
    assert!(matches!(
        err,
        DispatchError::Input(InputError::Unsupported(Key::Char('c')))
    ));
    assert_eq!(b.events(), vec![Down(Key::Ctrl), Up(Key::Ctrl)]);
}

#[test]
fn chord_release_continues_past_errors_and_returns_first() {
    let b = FailingBackend::new(None, Some(Key::Char('c')));
    let d = dispatcher_with(deck_windows(), b.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "copy").unwrap();
    let err = d.release(&mut s, None, "copy").unwrap_err();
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
    let mk = |id: &str, slot: u16, chord: &str| button(id, slot, ButtonMode::Hold, hotkey(chord));
    let deck = single_page_deck(2, vec![mk("a", 0, "f13"), mk("b", 1, "f14")]);
    let backend = Arc::new(RecordingBackend::default());
    let d = dispatcher_with(deck, backend.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "a").unwrap();
    d.press(&mut s, None, "b").unwrap();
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
    d.press(&mut s, None, "copy").unwrap();
    d.cancel(&mut s, None, "copy");
    assert!(b.events().is_empty());
    d.release(&mut s, None, "copy").unwrap();
    assert!(b.events().is_empty());
}

#[test]
fn cancel_after_hold_press_releases_key() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "ptt").unwrap();
    d.cancel(&mut s, None, "ptt");
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
    // A late release after the cancel must not release again.
    d.release(&mut s, None, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
}

#[test]
fn cancel_unknown_or_idle_is_ignored() {
    let (d, b) = setup();
    let mut s = DeviceSession::default();
    d.cancel(&mut s, None, "nope");
    d.cancel(&mut s, None, "copy");
    d.cancel(&mut s, None, "ptt");
    assert!(b.events().is_empty());
}

#[test]
fn cancel_hold_with_failing_key_up_does_not_panic() {
    let deck = single_page_deck(1, vec![button("h", 0, ButtonMode::Hold, hotkey("ctrl+c"))]);
    let b = FailingBackend::new(None, Some(Key::Char('c')));
    let d = dispatcher_with(deck, b.clone());
    let mut s = DeviceSession::default();
    d.press(&mut s, None, "h").unwrap();
    d.cancel(&mut s, None, "h"); // key-up of `c` fails; Ctrl must still be released
    let expected = vec![
        Down(Key::Ctrl),
        Down(Key::Char('c')),
        Up(Key::Char('c')),
        Up(Key::Ctrl),
    ];
    assert_eq!(b.events(), expected);
    // Chord forgotten: neither release nor release_all re-sends anything.
    d.release(&mut s, None, "h").unwrap();
    d.release_all(&mut s);
    assert_eq!(b.events(), expected);
}

// ------------------------------------------------------------ deck-driven behaviour

fn tap(d: &Dispatcher, s: &mut DeviceSession, id: &str) -> Result<Nav, DispatchError> {
    d.press(s, None, id)?;
    d.release(s, None, id)
}

#[test]
fn stale_page_press_is_ignored() {
    let r = Rig::new();
    let mut s = DeviceSession::new("main");
    // The phone still shows `other`; the session is on `main`.
    r.dispatcher.press(&mut s, Some("other"), "ptt").unwrap();
    assert_eq!(
        r.dispatcher.release(&mut s, Some("other"), "ptt"),
        Ok(Nav::Stay)
    );
    r.dispatcher.cancel(&mut s, Some("other"), "ptt");
    assert!(r.backend.events().is_empty());
    // Not an error even for an id that exists only on the stale page.
    r.dispatcher.press(&mut s, Some("other"), "home").unwrap();
    // Matching page id works.
    r.dispatcher.press(&mut s, Some("main"), "ptt").unwrap();
    assert_eq!(r.backend.events(), vec![Down(Key::F(13))]);
}

#[test]
fn page_open_and_back_per_session() {
    let r = Rig::new();
    let d = &r.dispatcher;
    let mut a = DeviceSession::new("main");
    let mut b = DeviceSession::new("main");
    assert_eq!(tap(d, &mut a, "folder"), Ok(Nav::Goto("sub".into())));
    assert_eq!(a.page_id, "sub");
    assert_eq!(b.page_id, "main", "the other session is unaffected");
    // Buttons resolve against the session's own page.
    assert_eq!(tap(d, &mut a, "inner"), Ok(Nav::Stay));
    assert_eq!(r.backend.events(), vec![Text("hi".into())]);
    assert!(matches!(
        tap(d, &mut a, "copy"),
        Err(DispatchError::UnknownButton(_))
    ));
    assert_eq!(tap(d, &mut b, "other"), Ok(Nav::Goto("other".into())));
    assert_eq!((a.page_id.as_str(), b.page_id.as_str()), ("sub", "other"));
    // The virtual Back button goes to the parent.
    assert_eq!(tap(d, &mut a, "__back"), Ok(Nav::Goto("main".into())));
    assert_eq!(a.page_id, "main");
    // Back on a root page has nowhere to go.
    assert!(matches!(
        tap(d, &mut a, "__back"),
        Err(DispatchError::UnknownButton(_))
    ));
    assert_eq!(tap(d, &mut b, "home"), Ok(Nav::Goto("main".into())));
}

#[test]
fn deleted_current_page_falls_back_home() {
    let r = Rig::new();
    let d = &r.dispatcher;
    let mut s = DeviceSession::new("main");
    tap(d, &mut s, "folder").unwrap();
    assert_eq!(s.page_id, "sub");
    let mut deck = r.deck.get();
    deck.pages.retain(|p| p.id != "sub");
    deck.pages[0].buttons.retain(|b| b.id != "folder");
    r.deck.save(deck).unwrap();
    // A press from the phone for the deleted page is stale: ignored, and the session is home.
    d.press(&mut s, Some("sub"), "inner").unwrap();
    assert_eq!(s.page_id, "main");
    assert!(r.backend.events().is_empty());
    assert_eq!(d.sync_page(&mut s).home, "main");
    tap(d, &mut s, "copy").unwrap();
    assert_eq!(r.backend.events().len(), 4);
}

#[test]
fn url_action_uses_launcher() {
    use deckstudio_core::launcher::LaunchCall;
    let r = Rig::new();
    let mut s = DeviceSession::new("main");
    tap(&r.dispatcher, &mut s, "web").unwrap();
    tap(&r.dispatcher, &mut s, "run").unwrap();
    assert_eq!(
        r.launcher.calls(),
        vec![
            LaunchCall::Url("https://example.com/x".into()),
            LaunchCall::Launch {
                target: "notepad".into(),
                args: vec!["a b".into(), "--c".into()],
            },
        ]
    );
}

#[test]
fn launch_failure_is_reported() {
    use deckstudio_core::launcher::RecordingLauncher;
    let r = Rig::with_launcher(RecordingLauncher::failing("no such program"));
    let mut s = DeviceSession::new("main");
    assert_eq!(
        tap(&r.dispatcher, &mut s, "run"),
        Err(DispatchError::Launch("no such program".into()))
    );
    assert_eq!(
        tap(&r.dispatcher, &mut s, "web"),
        Err(DispatchError::Launch("no such program".into()))
    );
    // The session is still usable.
    tap(&r.dispatcher, &mut s, "copy").unwrap();
}

#[test]
fn media_action_goes_to_the_backend() {
    use deckstudio_core::deck::MediaKey;
    let r = Rig::new();
    let mut s = DeviceSession::new("main");
    tap(&r.dispatcher, &mut s, "vol").unwrap();
    assert_eq!(r.backend.events(), vec![Media(MediaKey::VolUp)]);
}

#[test]
fn media_unsupported_on_macos_is_logged() {
    let deck = single_page_deck(
        1,
        vec![
            button(
                "m",
                0,
                ButtonMode::Tap,
                deckstudio_core::deck::ActionDef::Media {
                    key: MediaKey::Mute,
                },
            ),
            button("t", 0, ButtonMode::Tap, hotkey("f13")),
        ],
    );
    let mut deck = deck;
    deck.pages[0].cols = 2;
    deck.pages[0].buttons[1].slot = 1;
    let b = FailingBackend::new(None, None);
    let d = dispatcher_with(deck, b.clone());
    let mut s = DeviceSession::new("p");
    assert_eq!(
        tap(&d, &mut s, "m"),
        Err(DispatchError::Media(InputError::MediaUnsupported(
            MediaKey::Mute
        )))
    );
    // No panic, and the dispatcher keeps working.
    tap(&d, &mut s, "t").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
}

#[test]
fn sound_toggle_via_player() {
    use std::sync::atomic::Ordering;
    let r = Rig::new();
    let mut s = DeviceSession::new("main");
    tap(&r.dispatcher, &mut s, "beep").unwrap();
    assert_eq!(r.out.started.load(Ordering::SeqCst), 1);
    tap(&r.dispatcher, &mut s, "beep").unwrap();
    assert_eq!(r.out.started.load(Ordering::SeqCst), 1);
    assert!(
        r.out.states.lock().unwrap()[0]
            .stopped
            .load(Ordering::SeqCst)
    );
    tap(&r.dispatcher, &mut s, "beep").unwrap();
    assert_eq!(r.out.started.load(Ordering::SeqCst), 2);
}

#[test]
fn corrupt_or_missing_sound_is_an_error_not_a_crash() {
    use std::sync::atomic::Ordering;
    let r = Rig::new();
    let mut s = DeviceSession::new("main");
    r.out.fail.store(true, Ordering::SeqCst);
    assert!(matches!(
        tap(&r.dispatcher, &mut s, "beep"),
        Err(DispatchError::Sound(_))
    ));
    tap(&r.dispatcher, &mut s, "copy").unwrap();
    // File removed behind our back.
    let mut deck = r.deck.get();
    let deckstudio_core::deck::ActionDef::Sound { hash, .. } = &mut deck.pages[0].buttons[7].action
    else {
        panic!("beep is a sound");
    };
    *hash = "0123456789abcdef".into();
    r.deck.save(deck).unwrap();
    assert!(matches!(
        tap(&r.dispatcher, &mut s, "beep"),
        Err(DispatchError::Sound(m)) if m.contains("missing")
    ));
}
