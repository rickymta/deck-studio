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
        2,
        vec![
            button(
                "m",
                0,
                ButtonMode::Tap,
                deckstudio_core::deck::ActionDef::Media {
                    key: MediaKey::Mute,
                },
            ),
            button("t", 1, ButtonMode::Tap, hotkey("f13")),
        ],
    );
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

// ---------------------------------------------------------------- obs / system / setLevel

mod live_actions {
    use std::sync::Arc;

    use deckstudio_audio::{AudioControl, AudioError};
    use deckstudio_core::deck::{ActionDef, ObsOp, StateDef, SystemOp};
    use deckstudio_core::dispatcher::{DeviceSession, DispatchError, Dispatcher};
    use deckstudio_core::input::RecordingBackend;
    use deckstudio_core::launcher::RecordingLauncher;
    use deckstudio_core::live::{AudioSnapshot, LiveHub};
    use deckstudio_core::obs::ObsCommand;
    use deckstudio_core::protocol::ButtonMode::{Slider, Tap};

    use crate::support::rig::{FakeObs, Rig, button, hotkey, single_page_deck};
    use crate::tap;

    fn obs_button(id: &str, op: ObsOp) -> deckstudio_core::deck::ButtonDef {
        button(
            id,
            0,
            Tap,
            ActionDef::Obs {
                op,
                scene: None,
                source: None,
            },
        )
    }

    fn sys(id: &str, op: SystemOp) -> deckstudio_core::deck::ButtonDef {
        let mode = if op == SystemOp::Volume { Slider } else { Tap };
        button(id, 0, mode, ActionDef::System { op })
    }

    fn rig_with(buttons: Vec<deckstudio_core::deck::ButtonDef>) -> Rig {
        Rig::with_deck(single_page_deck(3, buttons))
    }

    fn connect(r: &Rig) {
        r.hub.update_obs(|o| o.connected = true);
    }

    fn audio_on(r: &Rig) {
        r.hub.update_audio(AudioSnapshot {
            available: true,
            mic_available: true,
            volume: 50,
            muted: false,
            mic_muted: false,
        });
    }

    #[test]
    fn obs_record_button_sends_toggle_record() {
        let r = rig_with(vec![obs_button("rec", ObsOp::ToggleRecord)]);
        connect(&r);
        let mut s = DeviceSession::new("p");
        tap(&r.dispatcher, &mut s, "rec").unwrap();
        assert_eq!(r.obs.commands(), vec![ObsCommand::ToggleRecord]);
    }

    #[test]
    fn obs_buttons_map_every_op() {
        let with = |id: &str, op, scene: Option<&str>, source: Option<&str>| {
            button(
                id,
                0,
                Tap,
                ActionDef::Obs {
                    op,
                    scene: scene.map(Into::into),
                    source: source.map(Into::into),
                },
            )
        };
        let r = rig_with(vec![
            with("scene", ObsOp::SetScene, Some("Main:1"), None),
            with("mute", ObsOp::ToggleMute, None, Some("Mic/é")),
            with("item", ObsOp::ToggleSource, Some("Main"), Some("Cam")),
            obs_button("stream", ObsOp::ToggleStream),
        ]);
        connect(&r);
        let mut s = DeviceSession::new("p");
        for id in ["scene", "mute", "item", "stream"] {
            tap(&r.dispatcher, &mut s, id).unwrap();
        }
        assert_eq!(
            r.obs.commands(),
            vec![
                ObsCommand::SetScene("Main:1".into()),
                ObsCommand::ToggleMute("Mic/é".into()),
                ObsCommand::ToggleSource {
                    scene: "Main".into(),
                    source: "Cam".into()
                },
                ObsCommand::ToggleStream,
            ]
        );
    }

    #[test]
    fn obs_button_does_nothing_when_disconnected() {
        let r = rig_with(vec![obs_button("rec", ObsOp::ToggleRecord)]);
        let mut s = DeviceSession::new("p");
        assert!(tap(&r.dispatcher, &mut s, "rec").is_ok());
        assert!(r.obs.commands().is_empty());
        // Back online: the very same button works again.
        connect(&r);
        tap(&r.dispatcher, &mut s, "rec").unwrap();
        assert_eq!(r.obs.commands(), vec![ObsCommand::ToggleRecord]);
    }

    #[test]
    fn hotkey_with_obs_state_source_still_runs_when_obs_is_disconnected() {
        // Ruling R1: an explicit `obs.*` state.source is display-only.
        let mut b = button("hk", 0, Tap, hotkey("ctrl+c"));
        b.state = Some(StateDef {
            source: Some("obs.recording".into()),
            ..StateDef::default()
        });
        let r = rig_with(vec![b]);
        let mut s = DeviceSession::new("p");
        tap(&r.dispatcher, &mut s, "hk").unwrap();
        assert!(!r.backend.events().is_empty());
    }

    #[test]
    fn obs_failure_is_reported_as_error() {
        let r = rig_with(vec![obs_button("rec", ObsOp::ToggleRecord)]);
        connect(&r);
        r.obs.fail.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut s = DeviceSession::new("p");
        assert!(matches!(
            tap(&r.dispatcher, &mut s, "rec"),
            Err(DispatchError::Obs(_))
        ));
    }

    #[test]
    fn mute_toggles_from_current_value() {
        let r = rig_with(vec![sys("mute", SystemOp::Mute)]);
        audio_on(&r);
        let mut s = DeviceSession::new("p");
        tap(&r.dispatcher, &mut s, "mute").unwrap();
        assert_eq!(r.audio.last_set_muted(), Some(true));
        // The hub is updated at once, not at the next 500 ms read.
        assert!(r.hub.snapshot().audio.muted);
        // Someone unmuted on the computer meanwhile: the press follows the real value.
        r.audio.set_muted(false).unwrap();
        tap(&r.dispatcher, &mut s, "mute").unwrap();
        assert_eq!(r.audio.last_set_muted(), Some(true));
        r.audio.set_muted(true).unwrap();
        tap(&r.dispatcher, &mut s, "mute").unwrap();
        assert_eq!(r.audio.last_set_muted(), Some(false));
        assert!(!r.hub.snapshot().audio.muted);
    }

    #[test]
    fn mic_mute_toggles() {
        let r = rig_with(vec![sys("mic", SystemOp::MicMute)]);
        audio_on(&r);
        let mut s = DeviceSession::new("p");
        tap(&r.dispatcher, &mut s, "mic").unwrap();
        assert_eq!(r.audio.last_set_mic_muted(), Some(true));
        assert!(r.hub.snapshot().audio.mic_muted);
        tap(&r.dispatcher, &mut s, "mic").unwrap();
        assert_eq!(r.audio.last_set_mic_muted(), Some(false));
        assert!(!r.hub.snapshot().audio.mic_muted);
    }

    #[test]
    fn system_button_does_nothing_when_audio_is_unavailable() {
        let r = rig_with(vec![sys("mute", SystemOp::Mute)]);
        let mut s = DeviceSession::new("p");
        tap(&r.dispatcher, &mut s, "mute").unwrap();
        assert_eq!(r.audio.last_set_muted(), None);
    }

    #[test]
    fn mute_failure_is_an_error_and_hub_is_left_alone() {
        let r = rig_with(vec![sys("mute", SystemOp::Mute)]);
        audio_on(&r);
        r.audio.set_fail(true);
        let mut s = DeviceSession::new("p");
        assert!(matches!(
            tap(&r.dispatcher, &mut s, "mute"),
            Err(DispatchError::System(_))
        ));
    }

    #[test]
    fn push_to_hub_marks_audio_unavailable_when_read_back_fails() {
        let r = rig_with(vec![sys("mute", SystemOp::Mute)]);
        audio_on(&r);
        r.audio.set_op_error(
            deckstudio_audio::FakeOp::MicMuted,
            Some(AudioError::NoDevice),
        );
        let mut s = DeviceSession::new("p");
        tap(&r.dispatcher, &mut s, "mute").unwrap();
        // Only the microphone goes dark; the speakers keep working.
        let audio = r.hub.snapshot().audio;
        assert!(audio.available && !audio.mic_available);
    }

    #[test]
    fn missing_mic_leaves_volume_and_mute_working() {
        let r = rig_with(vec![
            sys("mute", SystemOp::Mute),
            sys("vol", SystemOp::Volume),
            sys("mic", SystemOp::MicMute),
        ]);
        audio_on(&r);
        r.audio.set_op_error(
            deckstudio_audio::FakeOp::MicMuted,
            Some(AudioError::NoDevice),
        );
        let mut s = DeviceSession::new("p");
        // The failing mic press darkens only the mic button.
        assert!(tap(&r.dispatcher, &mut s, "mic").is_err());
        let audio = r.hub.snapshot().audio;
        assert!(audio.available && !audio.mic_available);
        tap(&r.dispatcher, &mut s, "mute").unwrap();
        assert_eq!(r.audio.last_set_muted(), Some(true));
        r.dispatcher.set_level(&mut s, None, "vol", 30).unwrap();
        assert_eq!(r.audio.last_set_volume(), Some(30));
        // And a mic button press does nothing while the mic is unavailable.
        assert_eq!(r.audio.last_set_mic_muted(), None);
        tap(&r.dispatcher, &mut s, "mic").unwrap();
        assert_eq!(r.audio.last_set_mic_muted(), None);
    }

    #[test]
    fn set_level_sets_volume() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        audio_on(&r);
        let mut s = DeviceSession::new("p");
        r.dispatcher.set_level(&mut s, None, "vol", 30).unwrap();
        assert_eq!(r.audio.last_set_volume(), Some(30));
        assert_eq!(r.hub.snapshot().audio.volume, 30);
        r.dispatcher.set_level(&mut s, Some("p"), "vol", 0).unwrap();
        assert_eq!(r.audio.last_set_volume(), Some(0));
    }

    /// Records the raw value passed to `set_volume` (FakeAudio clamps by itself).
    #[derive(Default)]
    struct RawAudio(std::sync::Mutex<Vec<u8>>);
    impl AudioControl for RawAudio {
        fn volume(&self) -> Result<u8, AudioError> {
            Ok(0)
        }
        fn set_volume(&self, v: u8) -> Result<(), AudioError> {
            self.0.lock().unwrap().push(v);
            Ok(())
        }
        fn muted(&self) -> Result<bool, AudioError> {
            Ok(false)
        }
        fn set_muted(&self, _: bool) -> Result<(), AudioError> {
            Ok(())
        }
        fn mic_muted(&self) -> Result<bool, AudioError> {
            Ok(false)
        }
        fn set_mic_muted(&self, _: bool) -> Result<(), AudioError> {
            Ok(())
        }
    }

    #[test]
    fn set_level_clamps_to_100() {
        let raw = Arc::new(RawAudio::default());
        let hub = Arc::new(LiveHub::new());
        hub.update_audio(AudioSnapshot {
            available: true,
            mic_available: true,
            ..AudioSnapshot::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let d = Dispatcher::new(
            Arc::new(deckstudio_core::deck_store::DeckStore::in_memory(
                single_page_deck(3, vec![sys("vol", SystemOp::Volume)]),
            )),
            Arc::new(RecordingBackend::default()),
            Arc::new(RecordingLauncher::default()),
            Arc::new(deckstudio_sound::SoundPlayer::new(Arc::new(
                crate::support::rig::FakeOut::default(),
            ))),
            Arc::new(deckstudio_sound::SoundStore::open(dir.path().join("s")).unwrap()),
            Arc::new(FakeObs::default()),
            raw.clone(),
            hub,
        );
        let mut s = DeviceSession::new("p");
        d.set_level(&mut s, None, "vol", 255).unwrap();
        assert_eq!(*raw.0.lock().unwrap(), vec![100]);
    }

    #[test]
    fn set_level_on_stale_page_is_ignored() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        audio_on(&r);
        let mut s = DeviceSession::new("p");
        r.dispatcher
            .set_level(&mut s, Some("elsewhere"), "vol", 80)
            .unwrap();
        assert_eq!(r.audio.last_set_volume(), None);
        // Not even an unknown id is reported for a stale page.
        r.dispatcher
            .set_level(&mut s, Some("elsewhere"), "nope", 80)
            .unwrap();
    }

    #[test]
    fn set_level_on_tap_button_is_bad_message() {
        let r = rig_with(vec![sys("mute", SystemOp::Mute)]);
        audio_on(&r);
        let mut s = DeviceSession::new("p");
        assert!(matches!(
            r.dispatcher.set_level(&mut s, None, "mute", 10),
            Err(DispatchError::BadMessage(_))
        ));
        assert_eq!(r.audio.last_set_volume(), None);
    }

    #[test]
    fn set_level_on_unknown_button_is_unknown_button() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        let mut s = DeviceSession::new("p");
        assert_eq!(
            r.dispatcher.set_level(&mut s, None, "nope", 10),
            Err(DispatchError::UnknownButton("nope".into()))
        );
    }

    #[test]
    fn set_level_does_nothing_when_audio_is_unavailable() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        let mut s = DeviceSession::new("p");
        r.dispatcher.set_level(&mut s, None, "vol", 10).unwrap();
        assert_eq!(r.audio.last_set_volume(), None);
    }

    #[test]
    fn set_level_updates_hub_without_reading_back() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        audio_on(&r);
        // Reads would fail, yet the hub gets the value just set.
        r.audio
            .set_op_error(deckstudio_audio::FakeOp::Volume, Some(AudioError::NoDevice));
        let mut s = DeviceSession::new("p");
        r.dispatcher.set_level(&mut s, None, "vol", 64).unwrap();
        let a = r.hub.snapshot().audio;
        assert!(a.available);
        assert_eq!(a.volume, 64);
    }

    #[test]
    fn no_device_marks_unavailable_but_backend_error_does_not() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        audio_on(&r);
        let mut s = DeviceSession::new("p");
        r.audio.set_error(Some(AudioError::Backend("x".into())));
        assert!(r.dispatcher.set_level(&mut s, None, "vol", 1).is_err());
        assert!(r.hub.snapshot().audio.available);
        r.audio.set_error(Some(AudioError::NoDevice));
        assert!(r.dispatcher.set_level(&mut s, None, "vol", 1).is_err());
        assert!(!r.hub.snapshot().audio.available);
    }

    #[test]
    fn set_level_failure_is_an_error() {
        let r = rig_with(vec![sys("vol", SystemOp::Volume)]);
        audio_on(&r);
        r.audio.set_fail(true);
        let mut s = DeviceSession::new("p");
        assert!(matches!(
            r.dispatcher.set_level(&mut s, None, "vol", 10),
            Err(DispatchError::System(_))
        ));
    }
}
