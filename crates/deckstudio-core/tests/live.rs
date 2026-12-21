use deckstudio_core::deck::*;
use deckstudio_core::live::*;
use deckstudio_core::protocol::{ButtonMode, FaceView, ServerMessage};

fn btn(id: &str, slot: u16, action: ActionDef) -> ButtonDef {
    ButtonDef {
        id: id.into(),
        slot,
        label: id.into(),
        face: Face::Glyph { text: "A".into() },
        bg: "#1F2937".into(),
        fg: "#E8ECF4".into(),
        mode: ButtonMode::Tap,
        action,
        state: None,
    }
}

fn obs(op: ObsOp, scene: Option<&str>, source: Option<&str>) -> ActionDef {
    ActionDef::Obs {
        op,
        scene: scene.map(Into::into),
        source: source.map(Into::into),
    }
}

fn sys(op: SystemOp) -> ActionDef {
    ActionDef::System { op }
}

fn deck(buttons: Vec<ButtonDef>) -> DeckConfig {
    DeckConfig {
        version: 1,
        home: "main".into(),
        pages: vec![PageConfig {
            id: "main".into(),
            name: "Main".into(),
            parent: None,
            rows: 3,
            cols: 5,
            buttons,
        }],
    }
}

fn connected() -> LiveSnapshot {
    let mut s = LiveSnapshot::default();
    s.obs.connected = true;
    s
}

fn no_icons(_: &Face) -> Option<String> {
    None
}

#[test]
fn defaults_are_disconnected_and_unavailable() {
    let s = LiveSnapshot::default();
    assert!(!s.obs.connected);
    assert!(!s.audio.available);
}

#[test]
fn record_button_on_when_recording_and_uses_on_bg() {
    let mut b = btn("rec", 0, obs(ObsOp::ToggleRecord, None, None));
    b.state = Some(StateDef {
        on_bg: Some("#B91C1C".into()),
        on_label: Some("REC".into()),
        on_face: Some(Face::Glyph { text: "R".into() }),
        ..StateDef::default()
    });
    let mut s = connected();
    let off = live_view(&b, &s);
    assert!(!off.on && !off.unavailable);
    assert_eq!((off.face, off.bg, off.label), (None, None, None));
    s.obs.recording = true;
    let on = live_view(&b, &s);
    assert!(on.on);
    assert_eq!(on.bg.as_deref(), Some("#B91C1C"));
    assert_eq!(on.label.as_deref(), Some("REC"));
    assert_eq!(on.face, Some(Face::Glyph { text: "R".into() }));
    // toLayout carries the on look
    let l = deck(vec![b]).to_layout("main", &no_icons, &s);
    assert!(l.buttons[0].on);
    assert_eq!(l.buttons[0].bg, "#B91C1C");
    assert_eq!(l.buttons[0].label, "REC");
}

#[test]
fn implicit_sources_for_every_obs_op() {
    let mut s = connected();
    s.obs.streaming = true;
    s.obs.scene = Some("Cam: 1".into());
    s.obs.muted.insert("Mic".into(), true);
    s.obs.visible.insert(("Cam: 1".into(), "Logo".into()), true);
    let on = |a| live_view(&btn("x", 0, a), &s).on;
    assert!(on(obs(ObsOp::ToggleStream, None, None)));
    assert!(!on(obs(ObsOp::ToggleRecord, None, None)));
    assert!(on(obs(ObsOp::SetScene, Some("Cam: 1"), None)));
    assert!(!on(obs(ObsOp::SetScene, Some("Other"), None)));
    assert!(on(obs(ObsOp::ToggleMute, None, Some("Mic"))));
    assert!(!on(obs(ObsOp::ToggleMute, None, Some("Renamed"))));
    assert!(on(obs(ObsOp::ToggleSource, Some("Cam: 1"), Some("Logo"))));
    // visibility is keyed by (scene, source)
    assert!(!on(obs(ObsOp::ToggleSource, Some("Other"), Some("Logo"))));
}

#[test]
fn obs_buttons_unavailable_when_disconnected() {
    let mut s = LiveSnapshot::default();
    s.obs.recording = true; // stale flags must not light anything
    s.obs.scene = Some("Cam".into());
    for a in [
        obs(ObsOp::ToggleRecord, None, None),
        obs(ObsOp::SetScene, Some("Cam"), None),
    ] {
        let v = live_view(&btn("x", 0, a), &s);
        assert!(v.unavailable && !v.on);
    }
    // a non-OBS button is not affected
    let v = live_view(
        &btn(
            "h",
            0,
            ActionDef::Hotkey {
                chord: "ctrl+c".into(),
            },
        ),
        &s,
    );
    assert!(!v.unavailable && !v.on);
}

#[test]
fn hotkey_with_obs_state_source_lights_up() {
    let mut b = btn(
        "h",
        0,
        ActionDef::Hotkey {
            chord: "ctrl+c".into(),
        },
    );
    b.state = Some(StateDef {
        source: Some("obs.recording".into()),
        ..StateDef::default()
    });
    let mut s = connected();
    assert!(!live_view(&b, &s).on);
    s.obs.recording = true;
    assert!(live_view(&b, &s).on);
    s.obs.connected = false;
    let v = live_view(&b, &s);
    assert!(v.unavailable && !v.on);

    // explicit source overrides the implicit one
    let mut m = btn("m", 0, obs(ObsOp::ToggleRecord, None, None));
    m.state = Some(StateDef {
        source: Some("obs.sourceMuted:a:b".into()),
        ..StateDef::default()
    });
    let mut s = connected();
    s.obs.recording = true;
    assert!(!live_view(&m, &s).on);
    s.obs.muted.insert("a:b".into(), true);
    assert!(live_view(&m, &s).on);
}

#[test]
fn volume_slider_carries_level() {
    let mut b = btn("v", 0, sys(SystemOp::Volume));
    b.mode = ButtonMode::Slider;
    let s = LiveSnapshot {
        audio: AudioSnapshot {
            available: true,
            mic_available: true,
            volume: 42,
            ..AudioSnapshot::default()
        },
        ..LiveSnapshot::default()
    };
    let v = live_view(&b, &s);
    assert_eq!((v.level, v.unavailable, v.on), (Some(42), false, false));
    let l = deck(vec![b]).to_layout("main", &no_icons, &s);
    assert_eq!(l.buttons[0].level, Some(42));
}

#[test]
fn mute_on_when_muted() {
    let mut s = LiveSnapshot::default();
    s.audio.available = true;
    s.audio.mic_available = true;
    let spk = btn("s", 0, sys(SystemOp::Mute));
    let mic = btn("m", 1, sys(SystemOp::MicMute));
    assert!(!live_view(&spk, &s).on && !live_view(&mic, &s).on);
    s.audio.muted = true;
    assert!(live_view(&spk, &s).on && !live_view(&mic, &s).on);
    s.audio.muted = false;
    s.audio.mic_muted = true;
    assert!(!live_view(&spk, &s).on && live_view(&mic, &s).on);
}

#[test]
fn audio_unavailable_marks_system_buttons() {
    let mut s = LiveSnapshot::default();
    s.audio.muted = true;
    s.audio.mic_muted = true;
    for op in [SystemOp::Mute, SystemOp::MicMute, SystemOp::Volume] {
        let v = live_view(&btn("x", 0, sys(op)), &s);
        assert!(v.unavailable && !v.on, "{op:?}");
    }
}

#[test]
fn missing_mic_only_darkens_the_mic_button() {
    let mut s = LiveSnapshot::default();
    s.audio.available = true;
    s.audio.muted = true;
    s.audio.mic_muted = true; // stale: no capture device
    let spk = live_view(&btn("s", 0, sys(SystemOp::Mute)), &s);
    let vol = live_view(&btn("v", 1, sys(SystemOp::Volume)), &s);
    let mic = live_view(&btn("m", 2, sys(SystemOp::MicMute)), &s);
    assert!(spk.on && !spk.unavailable);
    assert!(!vol.unavailable);
    assert!(mic.unavailable && !mic.on);
}

#[test]
fn hub_publishes_only_real_changes() {
    let hub = LiveHub::new();
    let mut rx = hub.subscribe();
    assert!(!rx.has_changed().unwrap());
    hub.update_obs(|o| o.connected = true);
    assert!(rx.has_changed().unwrap());
    rx.borrow_and_update();
    hub.update_obs(|o| o.connected = true);
    assert!(!rx.has_changed().unwrap());
    let a = AudioSnapshot {
        available: true,
        mic_available: true,
        volume: 7,
        ..AudioSnapshot::default()
    };
    hub.update_audio(a.clone());
    assert!(rx.has_changed().unwrap());
    assert_eq!(hub.snapshot().audio, a);
    assert!(hub.snapshot().obs.connected);
}

#[test]
fn state_message_contains_only_changed_buttons() {
    let d = deck(vec![
        btn("rec", 0, obs(ObsOp::ToggleRecord, None, None)),
        btn("stream", 1, obs(ObsOp::ToggleStream, None, None)),
        btn(
            "plain",
            2,
            ActionDef::Hotkey {
                chord: "ctrl+c".into(),
            },
        ),
    ]);
    let old = connected();
    assert!(state_message(&d, "main", &no_icons, &old, &old).is_none());
    let mut new = old.clone();
    new.obs.recording = true;
    let Some(ServerMessage::State { buttons }) = state_message(&d, "main", &no_icons, &old, &new)
    else {
        panic!("no state message");
    };
    assert_eq!(buttons.len(), 1);
    assert_eq!(buttons[0].id, "rec");
    assert!(buttons[0].on && !buttons[0].unavailable);
    // a change that touches no button on this page yields nothing
    let mut other = old.clone();
    other.obs.muted.insert("Mic".into(), true);
    assert!(state_message(&d, "main", &no_icons, &old, &other).is_none());
}

#[test]
fn state_message_restores_base_face_when_turning_off() {
    let mut b = btn("rec", 0, obs(ObsOp::ToggleRecord, None, None));
    b.state = Some(StateDef {
        on_face: Some(Face::Builtin { name: "rec".into() }),
        on_bg: Some("#B91C1C".into()),
        on_label: Some("REC".into()),
        ..StateDef::default()
    });
    let d = deck(vec![b]);
    let icons = |f: &Face| match f {
        Face::Builtin { name } => Some(format!("hash-{name}")),
        _ => None,
    };
    let off = connected();
    let mut on = off.clone();
    on.obs.recording = true;

    let Some(ServerMessage::State { buttons }) = state_message(&d, "main", &icons, &off, &on)
    else {
        panic!()
    };
    assert_eq!(
        buttons[0].face,
        Some(FaceView::Image {
            hash: "hash-rec".into()
        })
    );
    assert_eq!(buttons[0].bg.as_deref(), Some("#B91C1C"));
    assert_eq!(buttons[0].label.as_deref(), Some("REC"));

    let Some(ServerMessage::State { buttons }) = state_message(&d, "main", &icons, &on, &off)
    else {
        panic!()
    };
    assert!(!buttons[0].on);
    assert_eq!(buttons[0].face, Some(FaceView::Glyph { text: "A".into() }));
    assert_eq!(buttons[0].bg.as_deref(), Some("#1F2937"));
    assert_eq!(buttons[0].label.as_deref(), Some("rec"));
}

fn only_state(m: Option<ServerMessage>) -> Vec<deckstudio_core::protocol::ButtonState> {
    match m {
        Some(ServerMessage::State { buttons }) => buttons,
        other => panic!("expected state, got {other:?}"),
    }
}

#[test]
fn state_message_partial_override_leaves_other_fields_none() {
    let mut b = btn("rec", 0, obs(ObsOp::ToggleRecord, None, None));
    b.state = Some(StateDef {
        on_face: Some(Face::Glyph { text: "R".into() }),
        ..StateDef::default()
    });
    let d = deck(vec![b]);
    let off = connected();
    let mut on = off.clone();
    on.obs.recording = true;
    for (a, z) in [(&off, &on), (&on, &off)] {
        let bs = only_state(state_message(&d, "main", &no_icons, a, z));
        assert!(bs[0].face.is_some());
        assert_eq!((bs[0].bg.as_deref(), bs[0].label.as_deref()), (None, None));
    }
}

#[test]
fn state_message_unavailable_to_available() {
    let d = deck(vec![btn("rec", 0, obs(ObsOp::ToggleRecord, None, None))]);
    let down = LiveSnapshot::default();
    let mut up = connected();
    up.obs.recording = true;
    let bs = only_state(state_message(&d, "main", &no_icons, &down, &up));
    assert!(bs[0].on && !bs[0].unavailable);
    let bs = only_state(state_message(&d, "main", &no_icons, &up, &down));
    assert!(!bs[0].on && bs[0].unavailable);
}

#[test]
fn state_message_volume_change_carries_level() {
    let mut v = btn("v", 0, sys(SystemOp::Volume));
    v.mode = ButtonMode::Slider;
    let d = deck(vec![v]);
    let at = |volume| LiveSnapshot {
        audio: AudioSnapshot {
            available: true,
            mic_available: true,
            volume,
            ..AudioSnapshot::default()
        },
        ..LiveSnapshot::default()
    };
    let bs = only_state(state_message(&d, "main", &no_icons, &at(10), &at(55)));
    assert_eq!(bs[0].level, Some(55));
    assert!(state_message(&d, "main", &no_icons, &at(55), &at(55)).is_none());
}

#[test]
fn state_message_folder_page_never_includes_back() {
    let mut d = deck(vec![btn("rec", 0, obs(ObsOp::ToggleRecord, None, None))]);
    d.pages.push(PageConfig {
        id: "sub".into(),
        name: "Sub".into(),
        parent: Some("main".into()),
        rows: 3,
        cols: 5,
        buttons: vec![btn("rec2", 1, obs(ObsOp::ToggleRecord, None, None))],
    });
    let off = connected();
    let mut on = off.clone();
    on.obs.recording = true;
    let bs = only_state(state_message(&d, "sub", &no_icons, &off, &on));
    let ids: Vec<_> = bs.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["rec2"]);
}

#[test]
fn state_message_unknown_page_falls_back_to_home() {
    let d = deck(vec![btn("rec", 0, obs(ObsOp::ToggleRecord, None, None))]);
    let off = connected();
    let mut on = off.clone();
    on.obs.recording = true;
    let bs = only_state(state_message(&d, "nope", &no_icons, &off, &on));
    assert_eq!(bs[0].id, "rec");
}
