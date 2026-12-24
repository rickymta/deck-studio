use deckstudio_core::deck::*;
use deckstudio_core::protocol::{ButtonMode, FaceView};

fn btn(id: &str, slot: u16, action: ActionDef) -> ButtonDef {
    ButtonDef {
        id: id.into(),
        slot,
        label: id.into(),
        face: Face::None,
        bg: "#1F2937".into(),
        fg: "#E8ECF4".into(),
        mode: ButtonMode::Tap,
        action,
        state: None,
    }
}

fn hk(c: &str) -> ActionDef {
    ActionDef::Hotkey { chord: c.into() }
}

fn page(id: &str, parent: Option<&str>, buttons: Vec<ButtonDef>) -> PageConfig {
    PageConfig {
        id: id.into(),
        name: id.into(),
        parent: parent.map(Into::into),
        rows: 3,
        cols: 5,
        buttons,
    }
}

fn deck(pages: Vec<PageConfig>) -> DeckConfig {
    DeckConfig {
        version: 1,
        home: pages[0].id.clone(),
        pages,
    }
}

fn single(b: ButtonDef) -> DeckConfig {
    deck(vec![page("main", None, vec![b])])
}

fn goto(op: PageOp, target: &str) -> ActionDef {
    ActionDef::Page {
        op,
        target: Some(target.into()),
    }
}

#[test]
fn default_deck_has_office_and_dev_pages_with_volume() {
    let icons = tempfile::tempdir().unwrap();
    let icons = deckstudio_core::icon_store::IconStore::open(icons.path().join("icons")).unwrap();
    let slot = |p: &PageConfig, slot| {
        let b = p.buttons.iter().find(|b| b.slot == slot);
        b.map(|b| b.id.clone())
    };
    for os in [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux] {
        let d = default_deck(os);
        let ids: Vec<_> = d.pages.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["main", OFFICE_PAGE, DEV_PAGE]);
        for p in &d.pages[1..] {
            assert_eq!((p.rows, p.cols, p.parent.as_deref()), (4, 6, None));
            for b in &p.buttons {
                let Face::Builtin { name } = &b.face else {
                    panic!("{} has no built-in icon", b.id)
                };
                assert!(icons.builtin_hash(name).is_some(), "unknown icon {name}");
                // Nothing on these pages runs a command, which would need a confirmation first.
                assert!(!matches!(b.action, ActionDef::Command { .. }), "{}", b.id);
            }
        }
    }
    let w = default_deck(TargetOs::Windows);
    for p in &w.pages[1..] {
        assert_eq!(
            p.buttons.len(),
            24,
            "{}: every preset exists on Windows",
            p.id
        );
        assert_eq!(slot(p, 18), Some(format!("{}-system-volume", p.id)));
        assert_eq!(p.buttons[18].mode, ButtonMode::Slider);
    }
    let office = w.page(OFFICE_PAGE).unwrap();
    assert_eq!(slot(office, 12).unwrap(), "office-system-mic-mute-office");
    assert_eq!(slot(office, 17).unwrap(), "office-meeting-teams-leave");
    // macOS has no media keys: their places stay empty, the volume slider is there.
    let m = default_deck(TargetOs::MacOs);
    let dev = m.page(DEV_PAGE).unwrap();
    assert_eq!(slot(dev, 18).unwrap(), "dev-system-volume");
    assert_eq!(slot(dev, 19), None);
}

#[test]
fn default_deck_is_valid_and_has_six_buttons() {
    for os in [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux] {
        let d = default_deck(os);
        d.validate().unwrap();
        assert_eq!(d.home, "main");
        let p = d.page("main").unwrap();
        assert_eq!((p.rows, p.cols, p.buttons.len()), (3, 5, 6));
        let ids: Vec<_> = p.buttons.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["copy", "paste", "undo", "desktop", "hello", "ptt"]);
    }
    let w = default_deck(TargetOs::Windows);
    assert_eq!(w.find_button("main", "copy").unwrap().action, hk("ctrl+c"));
    assert_eq!(
        w.find_button("main", "desktop").unwrap().action,
        hk("meta+d")
    );
    assert_eq!(w.find_button("main", "ptt").unwrap().mode, ButtonMode::Hold);
}

#[test]
fn default_deck_buttons_use_built_in_icons() {
    let dir = tempfile::tempdir().unwrap();
    let icons = deckstudio_core::icon_store::IconStore::open(dir.path().join("icons")).unwrap();
    for os in [TargetOs::Windows, TargetOs::MacOs, TargetOs::Linux] {
        let d = default_deck(os);
        let faces: Vec<_> = d
            .page("main")
            .unwrap()
            .buttons
            .iter()
            .map(|b| {
                let Face::Builtin { name } = &b.face else {
                    panic!("{} has no built-in icon: {:?}", b.id, b.face)
                };
                assert!(icons.builtin_hash(name).is_some(), "unknown icon {name}");
                (b.id.as_str(), name.as_str())
            })
            .collect();
        assert_eq!(
            faces,
            [
                ("copy", "copy"),
                ("paste", "paste"),
                ("undo", "undo"),
                ("desktop", "desktop"),
                ("hello", "chat"),
                ("ptt", "push-to-talk"),
            ]
        );
    }
}

#[test]
fn default_deck_macos_uses_meta() {
    let d = default_deck(TargetOs::MacOs);
    assert_eq!(d.find_button("main", "copy").unwrap().action, hk("meta+c"));
    assert_eq!(d.find_button("main", "paste").unwrap().action, hk("meta+v"));
    assert_eq!(d.find_button("main", "undo").unwrap().action, hk("meta+z"));
    assert_eq!(d.find_button("main", "desktop").unwrap().action, hk("f11"));
}

#[test]
fn duplicate_button_id_across_pages_rejected() {
    let d = deck(vec![
        page("main", None, vec![btn("a", 1, hk("ctrl+c"))]),
        page("sub", Some("main"), vec![btn("a", 1, hk("ctrl+v"))]),
    ]);
    assert_eq!(d.validate(), Err(DeckError::DuplicateButton("a".into())));
}

#[test]
fn slot_zero_on_folder_rejected() {
    let d = deck(vec![
        page("main", None, vec![btn("a", 0, hk("ctrl+c"))]),
        page("sub", Some("main"), vec![btn("b", 0, hk("ctrl+v"))]),
    ]);
    assert!(matches!(
        d.validate(),
        Err(DeckError::SlotZeroReserved { .. })
    ));
}

#[test]
fn cycle_rejected() {
    let d = deck(vec![
        page("r", None, vec![]),
        page("a", Some("b"), vec![]),
        page("b", Some("a"), vec![]),
    ]);
    assert!(matches!(d.validate(), Err(DeckError::Cycle(_))));
    let own = deck(vec![page("r", None, vec![]), page("a", Some("a"), vec![])]);
    assert!(matches!(own.validate(), Err(DeckError::Cycle(_))));
}

#[test]
fn missing_target_rejected() {
    let d = single(btn("a", 0, goto(PageOp::Goto, "nope")));
    assert!(matches!(d.validate(), Err(DeckError::MissingTarget { .. })));
}

#[test]
fn open_requires_folder() {
    let d = deck(vec![
        page("main", None, vec![btn("a", 0, goto(PageOp::Open, "other"))]),
        page("other", None, vec![]),
    ]);
    assert!(matches!(
        d.validate(),
        Err(DeckError::OpenNeedsFolder { .. })
    ));
    let ok = deck(vec![
        page("main", None, vec![btn("a", 0, goto(PageOp::Open, "sub"))]),
        page("sub", Some("main"), vec![]),
    ]);
    ok.validate().unwrap();
}

#[test]
fn hold_requires_hotkey() {
    let mut b = btn("a", 0, ActionDef::Text { text: "x".into() });
    b.mode = ButtonMode::Hold;
    assert_eq!(
        single(b).validate(),
        Err(DeckError::HoldNeedsHotkey("a".into()))
    );
    let mut h = btn("a", 0, hk("f13"));
    h.mode = ButtonMode::Hold;
    single(h).validate().unwrap();
}

#[test]
fn url_must_be_http_or_https() {
    for bad in [
        "file:///x",
        "javascript:alert(1)",
        "ftp://x",
        "https://",
        "",
    ] {
        let d = single(btn("a", 0, ActionDef::Url { url: bad.into() }));
        assert!(
            matches!(d.validate(), Err(DeckError::BadUrl { .. })),
            "{bad}"
        );
    }
    for ok in ["http://example.com", "HTTPS://example.com/a?b=1"] {
        single(btn("a", 0, ActionDef::Url { url: ok.into() }))
            .validate()
            .unwrap();
    }
}

#[test]
fn bad_chord_rejected() {
    let d = single(btn("a", 0, hk("ctrl+nonsense")));
    assert!(matches!(d.validate(), Err(DeckError::BadChord { .. })));
}

#[test]
fn glyph_length_limit() {
    let glyph = |t: &str| {
        let mut b = btn("a", 0, hk("ctrl+c"));
        b.face = Face::Glyph { text: t.into() };
        single(b).validate()
    };
    glyph("A").unwrap();
    glyph("ABCD").unwrap();
    glyph("🎙\u{FE0F}").unwrap(); // emoji + variation selector = 1
    glyph("👨\u{200D}👩\u{200D}👧").unwrap(); // ZWJ family = 1
    glyph("🇻🇳").unwrap(); // flag = 1
    assert!(matches!(glyph(""), Err(DeckError::BadGlyph { .. })));
    assert!(matches!(glyph("ABCDE"), Err(DeckError::BadGlyph { .. })));
}

#[test]
fn to_layout_adds_back_on_folder() {
    let mut b = btn("a", 1, hk("ctrl+c"));
    b.face = Face::Builtin {
        name: "copy".into(),
    };
    let mut g = btn("g", 2, hk("ctrl+v"));
    g.face = Face::Glyph { text: "★".into() };
    let mut u = btn("u", 3, hk("ctrl+z"));
    u.face = Face::Builtin {
        name: "unknown".into(),
    };
    let d = deck(vec![
        page("main", None, vec![]),
        page("sub", Some("main"), vec![b, g, u]),
    ]);
    let resolve = |f: &Face| match f {
        Face::Builtin { name } if name == "copy" => Some("h_copy".to_string()),
        Face::Builtin { name } if name == "back" => Some("h_back".to_string()),
        _ => None,
    };
    let l = d.to_layout("sub", &resolve, &Default::default());
    assert_eq!((l.page_id.as_str(), l.rows, l.cols), ("sub", 3, 5));
    let back = &l.buttons[0];
    assert_eq!((back.id.as_str(), back.slot), (BACK_ID, 0));
    assert_eq!(back.label, "Back");
    assert_eq!(back.bg, "#374151");
    assert_eq!(
        back.face,
        FaceView::Image {
            hash: "h_back".into()
        }
    );
    assert_eq!(l.buttons.len(), 4);
    assert_eq!(
        l.buttons[1].face,
        FaceView::Image {
            hash: "h_copy".into()
        }
    );
    assert_eq!(l.buttons[2].face, FaceView::Glyph { text: "★".into() });
    assert_eq!(l.buttons[3].face, FaceView::None);
    // Home page gets no Back button.
    assert!(
        d.to_layout("main", &resolve, &Default::default())
            .buttons
            .is_empty()
    );
    // Virtual Back is findable only on folders.
    assert_eq!(
        d.find_button("sub", BACK_ID).unwrap().action,
        ActionDef::Page {
            op: PageOp::Back,
            target: None
        }
    );
    assert!(d.find_button("main", BACK_ID).is_none());
}

#[test]
fn hashes_exclude_builtin() {
    let mut a = btn(
        "a",
        0,
        ActionDef::Sound {
            hash: "s1".into(),
            volume: 50,
        },
    );
    a.face = Face::Image { hash: "i1".into() };
    let mut b = btn("b", 1, hk("ctrl+c"));
    b.face = Face::Builtin {
        name: "copy".into(),
    };
    let d = deck(vec![page("main", None, vec![a, b])]);
    assert_eq!(d.image_hashes(), ["i1".to_string()].into());
    assert_eq!(d.sound_hashes(), ["s1".to_string()].into());
}

#[test]
fn json_roundtrip_matches_spec_example() {
    let json = r##"{ "version": 1,
  "home": "main",
  "pages": [ { "id": "main", "name": "Main", "parent": null, "rows": 3, "cols": 5,
               "buttons": [ { "id": "b1", "slot": 0, "label": "Copy",
                              "face": { "kind": "builtin", "name": "copy" },
                              "bg": "#1F2937", "fg": "#E8ECF4", "mode": "tap",
                              "action": { "type": "hotkey", "chord": "ctrl+c" },
                              "state": null } ] } ] }"##;
    let d: DeckConfig = serde_json::from_str(json).unwrap();
    d.validate().unwrap();
    let b = d.find_button("main", "b1").unwrap();
    assert_eq!(
        b.face,
        Face::Builtin {
            name: "copy".into()
        }
    );
    assert_eq!(b.action, hk("ctrl+c"));
    let back = serde_json::to_value(&d).unwrap();
    assert_eq!(
        back,
        serde_json::from_str::<serde_json::Value>(json).unwrap()
    );
    for action in [
        ActionDef::Launch {
            target: "x".into(),
            args: vec!["a".into()],
        },
        ActionDef::Media {
            key: MediaKey::PlayPause,
        },
        ActionDef::Media {
            key: MediaKey::VolUp,
        },
        ActionDef::Page {
            op: PageOp::Back,
            target: None,
        },
    ] {
        let v = serde_json::to_value(&action).unwrap();
        assert_eq!(serde_json::from_value::<ActionDef>(v).unwrap(), action);
    }
    let v = serde_json::to_value(ActionDef::Media {
        key: MediaKey::PlayPause,
    })
    .unwrap();
    assert_eq!(v, serde_json::json!({"type":"media","key":"playPause"}));
}

#[test]
fn url_rejects_whitespace_controls_and_missing_host() {
    for bad in [
        " https://x",
        "https://x ",
        "https://x\r\n",
        "https://x/a b",
        "https://x\t",
        "https://x\u{0}",
        "https://x\u{7f}",
        "http:///",
        "https://#",
        "https://?x",
        "https:///path",
        "JavaScript:alert(1)",
    ] {
        let d = single(btn("a", 0, ActionDef::Url { url: bad.into() }));
        assert!(
            matches!(d.validate(), Err(DeckError::BadUrl { .. })),
            "{bad:?}"
        );
    }
    for ok in [
        "HTTPS://Example.com/a?b#c",
        "http://x",
        "https://x?q",
        "https://x#f",
    ] {
        single(btn("a", 0, ActionDef::Url { url: ok.into() }))
            .validate()
            .unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
}

#[test]
fn glyph_total_length_capped_at_32_chars() {
    let glyph = |t: &str| {
        let mut b = btn("a", 0, hk("ctrl+c"));
        b.face = Face::Glyph { text: t.into() };
        single(b).validate()
    };
    // A ZWJ chain counts as one symbol but is still bounded by raw length.
    let long = format!("👨{}", "\u{200D}👩".repeat(20));
    assert!(matches!(glyph(&long), Err(DeckError::BadGlyph { .. })));
    let ok = format!("A{}", "\u{FE0F}".repeat(31)); // 32 chars
    glyph(&ok).unwrap();
    let over = format!("A{}", "\u{FE0F}".repeat(32)); // 33 chars
    assert!(matches!(glyph(&over), Err(DeckError::BadGlyph { .. })));
}

#[test]
fn home_must_not_be_a_folder() {
    let d = DeckConfig {
        version: 1,
        home: "sub".into(),
        pages: vec![
            page("main", None, vec![]),
            page("sub", Some("main"), vec![]),
        ],
    };
    assert_eq!(d.validate(), Err(DeckError::HomeIsFolder("sub".into())));
}

#[test]
fn back_op_must_not_have_target() {
    let with_target = single(btn("a", 0, goto(PageOp::Back, "main")));
    assert!(matches!(
        with_target.validate(),
        Err(DeckError::BackHasTarget { .. })
    ));
    single(btn(
        "a",
        0,
        ActionDef::Page {
            op: PageOp::Back,
            target: None,
        },
    ))
    .validate()
    .unwrap();
}

#[test]
fn cycle_not_through_checked_page_rejected() {
    // c -> a, a -> b, b -> a: c itself is not on the cycle.
    let d = DeckConfig {
        version: 1,
        home: "r".into(),
        pages: vec![
            page("r", None, vec![]),
            page("c", Some("a"), vec![]),
            page("a", Some("b"), vec![]),
            page("b", Some("a"), vec![]),
        ],
    };
    assert!(matches!(d.validate(), Err(DeckError::Cycle(_))));
}

#[test]
fn long_chain_is_valid() {
    let mut pages = vec![page("p0", None, vec![])];
    for i in 1..=20 {
        pages.push(page(&format!("p{i}"), Some(&format!("p{}", i - 1)), vec![]));
    }
    deck(pages).validate().unwrap();
}

#[test]
fn to_layout_unknown_page_falls_back_to_home() {
    let d = deck(vec![page("main", None, vec![btn("a", 0, hk("ctrl+c"))])]);
    let l = d.to_layout("nope", &|_| None, &Default::default());
    assert_eq!(l.page_id, "main");
    assert_eq!(l.buttons.len(), 1);
}

#[test]
fn reserved_id_rejected() {
    let d = single(btn(BACK_ID, 1, hk("ctrl+c")));
    assert_eq!(d.validate(), Err(DeckError::ReservedId(BACK_ID.into())));
}

#[test]
fn bad_grid_rejected() {
    for (rows, cols) in [(0, 5), (3, 0), (9, 5), (3, 9)] {
        let mut p = page("main", None, vec![]);
        p.rows = rows;
        p.cols = cols;
        assert!(
            matches!(deck(vec![p]).validate(), Err(DeckError::BadGrid { .. })),
            "{rows}x{cols}"
        );
    }
}

#[test]
fn bad_volume_rejected() {
    let sound = |volume| {
        single(btn(
            "a",
            0,
            ActionDef::Sound {
                hash: "0123456789abcdef".into(),
                volume,
            },
        ))
        .validate()
    };
    sound(100).unwrap();
    assert!(matches!(sound(101), Err(DeckError::BadVolume { .. })));
}

#[test]
fn url_needs_a_host_and_no_invisible_chars() {
    for bad in [
        "http://:80",
        "https://user@",
        "https://user:pw@:443/x",
        "http://[]/x",
        "https://exa\u{200B}mple.com",
        "https://example.com/\u{202E}gpj",
        "https://example.com/\u{FEFF}",
    ] {
        let d = single(btn("a", 0, ActionDef::Url { url: bad.into() }));
        assert!(
            matches!(d.validate(), Err(DeckError::BadUrl { .. })),
            "{bad:?}"
        );
    }
    for ok in [
        "http://user@example.com:8080/x",
        "https://[::1]:8080/",
        "http://localhost",
    ] {
        single(btn("a", 0, ActionDef::Url { url: ok.into() }))
            .validate()
            .unwrap();
    }
}

#[test]
fn error_messages_name_the_actual_cause() {
    let url_err = |u: &str| {
        single(btn("a", 0, ActionDef::Url { url: u.into() }))
            .validate()
            .unwrap_err()
            .to_string()
    };
    assert!(
        url_err("https://").contains("no host"),
        "{}",
        url_err("https://")
    );
    assert!(url_err("ftp://x").contains("http://"));
    assert!(url_err("https://a\u{200B}b").contains("invisible"));
    let glyph_err = |t: &str| {
        let mut b = btn("a", 0, hk("ctrl+c"));
        b.face = Face::Glyph { text: t.into() };
        single(b).validate().unwrap_err().to_string()
    };
    assert!(glyph_err("ABCDE").contains("1 to 4"));
    assert!(glyph_err("A\u{200B}").contains("invisible"));
    assert!(glyph_err("\u{202E}A").contains("invisible"));
}

#[test]
fn glyph_allows_tag_flags_but_not_stray_tags() {
    let glyph = |t: &str| {
        let mut b = btn("a", 0, hk("ctrl+c"));
        b.face = Face::Glyph { text: t.into() };
        single(b).validate()
    };
    // England: black flag + "gbeng" tags + cancel tag.
    glyph("\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}").unwrap();
    // Scotland and Wales.
    glyph("\u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}").unwrap();
    glyph("\u{1F3F4}\u{E0067}\u{E0062}\u{E0077}\u{E006C}\u{E0073}\u{E007F}").unwrap();
    for bad in [
        "A\u{E0067}",                   // tag without the flag base
        "\u{E007F}",                    // cancel tag alone
        "\u{1F3F4}\u{E0067}\u{E0062}",  // unterminated
        "\u{1F3F4}\u{E007F}",           // cancel without any tag
        "\u{1F3F4}\u{E0067}A\u{E007F}", // text inside the sequence
        "\u{1F3F4}\u{200B}",            // other Cf
        "\u{E0001}",
    ] {
        assert!(
            matches!(glyph(bad), Err(DeckError::BadGlyph { .. })),
            "{bad:?}"
        );
    }
}

// ---- wave B: obs / system / slider / state ----

fn obs(op: ObsOp, scene: Option<&str>, source: Option<&str>) -> ActionDef {
    ActionDef::Obs {
        op,
        scene: scene.map(Into::into),
        source: source.map(Into::into),
    }
}

fn with_state(mut b: ButtonDef, source: Option<&str>) -> ButtonDef {
    b.state = Some(StateDef {
        source: source.map(Into::into),
        ..StateDef::default()
    });
    b
}

#[test]
fn obs_actions_require_their_fields() {
    let ok = [
        obs(ObsOp::SetScene, Some("Cam"), None),
        obs(ObsOp::ToggleRecord, None, None),
        obs(ObsOp::ToggleStream, None, None),
        obs(ObsOp::ToggleMute, None, Some("Mic")),
        obs(ObsOp::ToggleSource, Some("Cam"), Some("Logo")),
    ];
    for a in ok {
        single(btn("b", 0, a)).validate().unwrap();
    }
    let bad = [
        (obs(ObsOp::SetScene, None, None), "scene"),
        (obs(ObsOp::SetScene, Some(""), None), "scene"),
        (obs(ObsOp::ToggleMute, Some("Cam"), None), "source"),
        (obs(ObsOp::ToggleSource, None, Some("Logo")), "scene"),
        (obs(ObsOp::ToggleSource, Some("Cam"), None), "source"),
    ];
    for (a, want) in bad {
        match single(btn("b", 0, a.clone())).validate() {
            Err(DeckError::ObsMissingField { button, field }) => {
                assert_eq!((button.as_str(), field), ("b", want), "{a:?}");
            }
            other => panic!("{a:?}: {other:?}"),
        }
    }
}

#[test]
fn slider_only_with_system_volume() {
    let vol = ActionDef::System {
        op: SystemOp::Volume,
    };
    let mut slider = btn("v", 0, vol.clone());
    slider.mode = ButtonMode::Slider;
    single(slider).validate().unwrap();
    // volume without slider
    assert_eq!(
        single(btn("v", 0, vol)).validate(),
        Err(DeckError::VolumeNeedsSlider("v".into()))
    );
    // slider with another action
    for a in [
        hk("ctrl+c"),
        ActionDef::System { op: SystemOp::Mute },
        obs(ObsOp::ToggleRecord, None, None),
    ] {
        let mut b = btn("s", 0, a);
        b.mode = ButtonMode::Slider;
        assert_eq!(
            single(b).validate(),
            Err(DeckError::SliderNeedsVolume("s".into()))
        );
    }
    // mute / micMute use tap
    for op in [SystemOp::Mute, SystemOp::MicMute] {
        single(btn("m", 0, ActionDef::System { op }))
            .validate()
            .unwrap();
    }
}

#[test]
fn state_source_forms() {
    for ok in [
        "obs.recording",
        "obs.streaming",
        "obs.sourceMuted:Mic",
        "obs.scene:Cam",
    ] {
        single(with_state(btn("b", 0, hk("ctrl+c")), Some(ok)))
            .validate()
            .unwrap_or_else(|e| panic!("{ok}: {e}"));
    }
    for bad in [
        "obs.scene:",
        "obs.recording:x",
        "obs.sourceVisible:Cam",
        "obs.bogus",
        "",
    ] {
        assert!(
            matches!(
                single(with_state(btn("b", 0, hk("ctrl+c")), Some(bad))).validate(),
                Err(DeckError::BadStateSource { .. })
            ),
            "{bad}"
        );
    }
}

#[test]
fn scene_name_with_colon_is_kept() {
    assert_eq!(
        parse_state_source("obs.scene:Cam: 1"),
        Ok(StateSource::Scene("Cam: 1".into()))
    );
    assert_eq!(
        parse_state_source("obs.sourceMuted:a:b/ü c"),
        Ok(StateSource::SourceMuted("a:b/ü c".into()))
    );
}

#[test]
fn state_colors_and_faces_are_validated() {
    let mut b = btn("b", 0, hk("ctrl+c"));
    b.state = Some(StateDef {
        on_bg: Some("#B91C1C".into()),
        on_face: Some(Face::Glyph {
            text: "🔴".into()
        }),
        ..StateDef::default()
    });
    single(b.clone()).validate().unwrap();
    for bad in ["B91C1C", "#B91C1", "#GGGGGG", "red"] {
        b.state.as_mut().unwrap().on_bg = Some(bad.into());
        assert!(
            matches!(
                single(b.clone()).validate(),
                Err(DeckError::BadStateColor { .. })
            ),
            "{bad}"
        );
    }
    b.state.as_mut().unwrap().on_bg = None;
    b.state.as_mut().unwrap().on_face = Some(Face::Glyph {
        text: "toolong".into(),
    });
    assert!(matches!(
        single(b).validate(),
        Err(DeckError::BadGlyph { .. })
    ));
}

#[test]
fn old_deck_with_null_state_still_loads() {
    let json = r##"{ "version": 1, "home": "main", "pages": [
      { "id": "main", "name": "Main", "parent": null, "rows": 3, "cols": 5, "buttons": [
        { "id": "a", "slot": 0, "label": "A", "face": {"kind":"none"}, "bg": "#000000", "fg": "#ffffff",
          "mode": "tap", "action": {"type":"hotkey","chord":"ctrl+c"}, "state": null },
        { "id": "r", "slot": 1, "label": "R", "face": {"kind":"none"}, "bg": "#000000", "fg": "#ffffff",
          "mode": "tap", "action": {"type":"obs","op":"toggleRecord"},
          "state": {"onBg":"#B91C1C"} } ] } ] }"##;
    let d: DeckConfig = serde_json::from_str(json).unwrap();
    d.validate().unwrap();
    assert_eq!(d.pages[0].buttons[0].state, None);
    assert_eq!(
        d.pages[0].buttons[1]
            .state
            .as_ref()
            .unwrap()
            .on_bg
            .as_deref(),
        Some("#B91C1C")
    );
}

#[test]
fn image_hashes_include_on_face() {
    let mut b = btn("b", 0, hk("ctrl+c"));
    b.face = Face::Image {
        hash: "aaaa".into(),
    };
    b.state = Some(StateDef {
        on_face: Some(Face::Image {
            hash: "bbbb".into(),
        }),
        ..StateDef::default()
    });
    let h = single(b).image_hashes();
    assert!(h.contains("aaaa") && h.contains("bbbb"), "{h:?}");
}

#[test]
fn slider_rejects_state_source() {
    let mut b = btn(
        "v",
        0,
        ActionDef::System {
            op: SystemOp::Volume,
        },
    );
    b.mode = ButtonMode::Slider;
    b.state = Some(StateDef {
        source: Some("obs.recording".into()),
        ..StateDef::default()
    });
    let err = single(b).validate().unwrap_err();
    assert_eq!(err, DeckError::SliderHasStateSource("v".into()));
    assert!(err.to_string().contains("`v`"));
}

#[test]
fn system_button_rejects_explicit_state_source() {
    for op in [SystemOp::Mute, SystemOp::MicMute] {
        let mut b = btn("m", 0, ActionDef::System { op });
        b.state = Some(StateDef {
            source: Some("obs.recording".into()),
            ..StateDef::default()
        });
        let err = single(b).validate().unwrap_err();
        assert_eq!(err, DeckError::SystemHasStateSource("m".into()));
        assert_eq!(
            err.to_string(),
            "button `m`: a system button has its own state and cannot have a state source"
        );
    }
}

fn confirm_btn(id: &str, action: ActionDef) -> ButtonDef {
    let mut b = btn(id, 1, action);
    b.mode = ButtonMode::Confirm;
    b
}

#[test]
fn new_actions_round_trip() {
    let cases = [
        (
            ActionDef::Command {
                program: "git".into(),
                args: vec!["pull".into()],
                cwd: Some("/repo".into()),
                confirmed: Some("abc".into()),
            },
            serde_json::json!({"type":"command","program":"git","args":["pull"],"cwd":"/repo","confirmed":"abc"}),
        ),
        (
            ActionDef::Power { op: PowerOp::Sleep },
            serde_json::json!({"type":"power","op":"sleep"}),
        ),
        (
            ActionDef::Monitor {
                metric: Metric::Net,
            },
            serde_json::json!({"type":"monitor","metric":"net"}),
        ),
        (
            ActionDef::Timer { minutes: 25 },
            serde_json::json!({"type":"timer","minutes":25}),
        ),
        (
            ActionDef::Brightness {
                op: BrightnessOp::Up,
            },
            serde_json::json!({"type":"brightness","op":"up"}),
        ),
    ];
    for (action, json) in cases {
        assert_eq!(serde_json::to_value(&action).unwrap(), json);
        assert_eq!(serde_json::from_value::<ActionDef>(json).unwrap(), action);
    }
    // cwd/confirmed/args are optional on input.
    let a: ActionDef =
        serde_json::from_value(serde_json::json!({"type":"command","program":"x"})).unwrap();
    assert_eq!(
        a,
        ActionDef::Command {
            program: "x".into(),
            args: vec![],
            cwd: None,
            confirmed: None
        }
    );
    assert_eq!(
        serde_json::to_value(ButtonMode::Confirm).unwrap(),
        "confirm"
    );
    for (m, s) in [
        (Metric::Cpu, "cpu"),
        (Metric::Ram, "ram"),
        (Metric::Gpu, "gpu"),
    ] {
        assert_eq!(serde_json::to_value(m).unwrap(), s);
    }
    for (o, s) in [
        (PowerOp::Restart, "restart"),
        (PowerOp::Shutdown, "shutdown"),
    ] {
        assert_eq!(serde_json::to_value(o).unwrap(), s);
    }
    assert_eq!(serde_json::to_value(BrightnessOp::Down).unwrap(), "down");
    // An unconfirmed command is valid; it is only blocked at run time.
    single(btn(
        "c",
        1,
        ActionDef::Command {
            program: "git".into(),
            args: vec![],
            cwd: None,
            confirmed: None,
        },
    ))
    .validate()
    .unwrap();
}

#[test]
fn power_requires_confirm_mode_and_back() {
    let power = || ActionDef::Power {
        op: PowerOp::Shutdown,
    };
    single(confirm_btn("p", power())).validate().unwrap();
    assert!(matches!(
        single(btn("p", 1, power())).validate(),
        Err(DeckError::PowerNeedsConfirm(id)) if id == "p"
    ));
    assert!(matches!(
        single(confirm_btn("t", hk("Ctrl+C"))).validate(),
        Err(DeckError::ConfirmNeedsPower(id)) if id == "t"
    ));
    // hold stays hotkey-only
    let mut b = btn("h", 1, ActionDef::Timer { minutes: 5 });
    b.mode = ButtonMode::Hold;
    assert!(matches!(
        single(b).validate(),
        Err(DeckError::HoldNeedsHotkey(_))
    ));
}

#[test]
fn timer_minutes_range() {
    for (m, ok) in [(0, false), (1, true), (180, true), (181, false)] {
        let r = single(btn("t", 1, ActionDef::Timer { minutes: m })).validate();
        assert_eq!(r.is_ok(), ok, "minutes {m}");
    }
    let cmd = |program: &str, cwd: Option<&str>| {
        single(btn(
            "c",
            1,
            ActionDef::Command {
                program: program.into(),
                args: vec![],
                cwd: cwd.map(Into::into),
                confirmed: None,
            },
        ))
        .validate()
    };
    assert!(cmd("  ", None).is_err());
    assert!(cmd("git", Some(" ")).is_err());
    assert!(cmd("git", Some("/r")).is_ok());
}

#[test]
fn command_hash_is_stable_and_changes_with_args() {
    let a = vec!["commit".to_string(), "-am".to_string(), "WIP".to_string()];
    // FIXED vector: Task 5 ports this to TypeScript and must match.
    // input: serde_json::to_string(&("git", ["commit","-am","WIP"], Some("/repo")))
    //      = ["git",["commit","-am","WIP"],"/repo"]
    assert_eq!(
        command_hash("git", &a, Some("/repo")),
        "7adae635f07faff40c57042ed5d0246b3c3707e79f235e2fd6721610f1917dee"
    );
    let h = command_hash("git", &a, None);
    assert_eq!(h, command_hash("git", &a, None));
    assert_eq!(h.len(), 64);
    assert!(
        h.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    );
    let mut b = a.clone();
    b[2] = "WIP2".into();
    assert_ne!(h, command_hash("git", &b, None));
    assert_ne!(h, command_hash("git", &a, Some("/repo")));
    assert_ne!(h, command_hash("git2", &a, None));
}
