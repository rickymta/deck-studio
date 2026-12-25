use std::collections::HashSet;

use deckstudio_core::dashboard::SlideSetting;
use deckstudio_core::deck::{TargetOs, default_deck};
use deckstudio_core::panel::*;
use deckstudio_core::protocol::SlideId;
use serde_json::json;

fn widget(id: &str, x: u8, y: u8, w: u8, h: u8, kind: WidgetKind) -> Widget {
    Widget {
        id: id.into(),
        x,
        y,
        w,
        h,
        kind,
    }
}

fn battery(id: &str, x: u8, y: u8) -> Widget {
    widget(id, x, y, 2, 1, WidgetKind::Battery {})
}

fn page(id: &str, widgets: Vec<Widget>) -> PanelPage {
    PanelPage {
        id: id.into(),
        name: id.into(),
        icon: "home".into(),
        enabled: true,
        widgets,
    }
}

fn panel(pages: Vec<PanelPage>) -> PanelConfig {
    PanelConfig {
        version: PANEL_VERSION,
        pages,
    }
}

fn check(widgets: Vec<Widget>) -> Result<(), PanelError> {
    panel(vec![page("p", widgets)]).validate()
}

fn check_kind(kind: WidgetKind) -> Result<(), PanelError> {
    check(vec![widget("w", 0, 0, 12, 6, kind)])
}

/// `(x, y, w, h)` in grid cells.
type Rect = (u8, u8, u8, u8);

fn at(w: &Widget) -> Rect {
    (w.x, w.y, w.w, w.h)
}

#[test]
fn catalog_has_the_15_types_with_spec_sizes() {
    let c = catalog();
    assert_eq!(
        c.iter().map(|s| s.r#type).collect::<Vec<_>>(),
        [
            "clock",
            "worldClock",
            "countdown",
            "calendar",
            "weather",
            "todo",
            "note",
            "battery",
            "metric",
            "chart",
            "memory",
            "processes",
            "media",
            "speaker",
            "deck"
        ]
    );
    let sizes: Vec<_> = c.iter().map(|s| (s.w, s.h, s.min_w, s.min_h)).collect();
    assert_eq!(
        sizes,
        [
            (6, 3, 3, 2),
            (4, 2, 2, 1),
            (3, 2, 2, 1),
            (4, 4, 3, 3),
            (4, 2, 3, 1),
            (4, 4, 3, 2),
            (3, 2, 2, 1),
            (2, 1, 2, 1),
            (3, 2, 2, 1),
            (6, 3, 3, 2),
            (6, 3, 3, 2),
            (4, 3, 3, 2),
            (6, 3, 4, 2),
            (3, 2, 2, 1),
            (12, 6, 2, 1),
        ]
    );
    assert!(
        c.iter()
            .all(|s| !s.name.is_empty() && !s.group.is_empty() && !s.description.is_empty())
    );
}

#[test]
fn every_type_name_round_trips_and_finds_its_spec() {
    for spec in catalog() {
        let w: Widget = serde_json::from_value(
            json!({"id":"w","type":spec.r#type,"x":0,"y":0,"w":spec.w,"h":spec.h}),
        )
        .unwrap();
        assert_eq!(w.kind.type_name(), spec.r#type);
        assert_eq!(w.kind.spec(), spec);
        let out = serde_json::to_value(&w).unwrap();
        assert_eq!(out["type"], spec.r#type);
        assert!(out["options"].is_object());
        assert_eq!(serde_json::from_value::<Widget>(out).unwrap(), w);
        assert_eq!(check(vec![w]), Ok(()), "{} at default size", spec.r#type);
    }
}

#[test]
fn every_template_validates_as_a_page() {
    let all = templates();
    assert_eq!(
        all.iter().map(|t| (t.id, t.name)).collect::<Vec<_>>(),
        [
            ("home", "Home"),
            ("system", "System"),
            ("deck", "Deck"),
            ("planner", "Planner"),
            ("music", "Music"),
            ("office", "Office & Call"),
            ("dev", "Dev")
        ]
    );
    for t in all {
        let p = page_from_template(t.id, &HashSet::new()).unwrap();
        assert_eq!(p.id, t.id);
        assert_eq!(p.widgets, t.widgets);
        assert!(p.enabled);
        assert_eq!(panel(vec![p]).validate(), Ok(()), "template {}", t.id);
    }
    assert_eq!(page_from_template("nope", &HashSet::new()), None);
}

#[test]
fn home_template_matches_the_spec_rects() {
    let p = page_from_template("home", &HashSet::new()).unwrap();
    let w = &p.widgets;
    assert_eq!(w.len(), 7);
    assert_eq!(at(&w[0]), (0, 0, 6, 3));
    assert_eq!(
        w[0].kind,
        WidgetKind::Clock {
            seconds: true,
            date: true,
            status: true,
            hour12: false
        }
    );
    assert_eq!(at(&w[1]), (0, 3, 6, 1));
    assert_eq!(w[1].kind.type_name(), "weather");
    assert_eq!(at(&w[2]), (6, 0, 6, 4));
    assert_eq!(w[2].kind, WidgetKind::Media {});
    let sources = [
        MetricSource::Cpu,
        MetricSource::Gpu,
        MetricSource::Ram,
        MetricSource::Net,
    ];
    for (i, source) in sources.into_iter().enumerate() {
        let m = &w[3 + i];
        assert_eq!(at(m), (3 * i as u8, 4, 3, 2));
        assert_eq!(
            m.kind,
            WidgetKind::Metric {
                source,
                chart: true
            }
        );
    }
}

#[test]
fn other_templates_match_the_spec_rects() {
    let rects = |id: &str| -> Vec<(&'static str, Rect)> {
        page_from_template(id, &HashSet::new())
            .unwrap()
            .widgets
            .iter()
            .map(|w| (w.kind.type_name(), at(w)))
            .collect()
    };
    assert_eq!(
        rects("system"),
        [
            ("chart", (0, 0, 6, 3)),
            ("chart", (6, 0, 6, 3)),
            ("memory", (0, 3, 6, 3)),
            ("chart", (6, 3, 6, 3))
        ]
    );
    assert_eq!(rects("deck"), [("deck", (0, 0, 12, 6))]);
    assert_eq!(
        rects("planner"),
        [
            ("clock", (0, 0, 4, 2)),
            ("weather", (0, 2, 4, 4)),
            ("calendar", (4, 0, 4, 6)),
            ("todo", (8, 0, 4, 6))
        ]
    );
    assert_eq!(
        rects("music"),
        [
            ("media", (0, 0, 8, 6)),
            ("clock", (8, 0, 4, 2)),
            ("metric", (8, 2, 4, 2)),
            ("metric", (8, 4, 4, 2))
        ]
    );

    let kinds = |id: &str| -> Vec<WidgetKind> {
        page_from_template(id, &HashSet::new())
            .unwrap()
            .widgets
            .into_iter()
            .map(|w| w.kind)
            .collect()
    };
    let system = kinds("system");
    for (i, source) in [
        (0, ChartSource::Cpu),
        (1, ChartSource::Gpu),
        (3, ChartSource::Net),
    ] {
        assert_eq!(system[i], WidgetKind::Chart { source });
    }
    let planner = kinds("planner");
    assert!(matches!(
        planner[0],
        WidgetKind::Clock { status: false, .. }
    ));
    assert_eq!(planner[1], WidgetKind::Weather { forecast: true });
    let music = kinds("music");
    for (i, source) in [(2, MetricSource::Cpu), (3, MetricSource::Net)] {
        assert_eq!(
            music[i],
            WidgetKind::Metric {
                source,
                chart: true
            }
        );
    }
}

#[test]
fn widget_json_shape_and_defaults() {
    let w: Widget =
        serde_json::from_str(r#"{"id":"w1","type":"clock","x":0,"y":0,"w":6,"h":3}"#).unwrap();
    assert_eq!(
        w.kind,
        WidgetKind::Clock {
            seconds: true,
            date: true,
            status: false,
            hour12: false
        }
    );
    assert_eq!(
        serde_json::to_value(&w).unwrap(),
        json!({"id":"w1","type":"clock","x":0,"y":0,"w":6,"h":3,
            "options":{"seconds":true,"date":true,"status":false,"hour12":false}})
    );
}

#[test]
fn every_option_has_its_default_and_wire_name() {
    let defaults = [
        ("worldClock", json!({"zones":[]})),
        ("countdown", json!({"title":"","target":""})),
        ("calendar", json!({"weekStart":"mon"})),
        ("weather", json!({"forecast":true})),
        ("todo", json!({"showDone":true})),
        ("note", json!({"title":"","text":""})),
        ("battery", json!({})),
        ("metric", json!({"source":"cpu","chart":true})),
        ("chart", json!({"source":"cpu"})),
        ("memory", json!({})),
        ("processes", json!({"sort":"cpu"})),
        ("media", json!({})),
        ("speaker", json!({})),
        ("deck", json!({})),
    ];
    for (kind, options) in defaults {
        let w: Widget =
            serde_json::from_value(json!({"id":"w","type":kind,"x":0,"y":0,"w":12,"h":6})).unwrap();
        assert_eq!(
            serde_json::to_value(&w).unwrap()["options"],
            options,
            "{kind}"
        );
    }
}

#[test]
fn unknown_option_key_and_unknown_type_are_rejected() {
    let parse = |kind: &str, options: serde_json::Value| {
        serde_json::from_value::<Widget>(
            json!({"id":"w","type":kind,"x":0,"y":0,"w":6,"h":3,"options":options}),
        )
    };
    for spec in catalog() {
        assert!(
            parse(spec.r#type, json!({"nope":1})).is_err(),
            "{} accepted an unknown option",
            spec.r#type
        );
    }
    assert!(parse("nope", json!({})).is_err());
    assert!(parse("battery", json!([])).is_err());
    assert!(parse("clock", json!([true])).is_err());
    assert!(parse("metric", json!({"source":"disk"})).is_err());
    let zone = json!({"label":"a","tz":"UTC","nope":1});
    assert!(parse("worldClock", json!({"zones":[zone]})).is_err());
}

#[test]
fn overlap_off_grid_and_below_min_are_rejected() {
    assert_eq!(
        check(vec![battery("a", 0, 0), battery("b", 1, 0)]),
        Err(PanelError::Overlap {
            page: "p".into(),
            widget: "b".into(),
            other: "a".into()
        })
    );
    // Touching edges is not overlapping.
    assert_eq!(
        check(vec![
            battery("a", 0, 0),
            battery("b", 2, 0),
            battery("c", 0, 1)
        ]),
        Ok(())
    );
    let off = Err(PanelError::OffGrid {
        page: "p".into(),
        widget: "a".into(),
    });
    assert_eq!(check(vec![battery("a", 11, 0)]), off);
    assert_eq!(check(vec![battery("a", 0, 6)]), off);
    assert_eq!(check(vec![battery("a", 255, 0)]), off);
    assert_eq!(check(vec![battery("a", 10, 5)]), Ok(()));
    let small = Err(PanelError::TooSmall {
        page: "p".into(),
        widget: "a".into(),
        min_w: 4,
        min_h: 2,
    });
    let media = |w, h| check(vec![widget("a", 0, 0, w, h, WidgetKind::Media {})]);
    assert_eq!(media(3, 2), small);
    assert_eq!(media(4, 1), small);
    assert_eq!(media(4, 2), Ok(()));
    let empty = Err(PanelError::EmptyWidget {
        page: "p".into(),
        widget: "a".into(),
    });
    assert_eq!(media(0, 2), empty);
    assert_eq!(media(4, 0), empty);
}

#[test]
fn errors_name_the_page_and_widget() {
    let text = check(vec![battery("first", 0, 0), battery("second", 0, 0)])
        .unwrap_err()
        .to_string();
    assert!(text.contains("`p`"), "{text}");
    assert!(text.contains("`second`"), "{text}");
}

#[test]
fn needs_an_enabled_page_and_unique_ids() {
    let ok = page("a", vec![]);
    assert_eq!(
        PanelConfig {
            version: 2,
            pages: vec![ok.clone()]
        }
        .validate(),
        Err(PanelError::BadVersion(2))
    );
    assert_eq!(panel(vec![]).validate(), Err(PanelError::BadPageCount(0)));
    let many = |n: usize| panel((0..n).map(|i| page(&format!("p{i}"), vec![])).collect());
    assert_eq!(many(16).validate(), Ok(()));
    assert_eq!(many(17).validate(), Err(PanelError::BadPageCount(17)));

    let mut off = ok.clone();
    off.enabled = false;
    assert_eq!(panel(vec![off]).validate(), Err(PanelError::NoEnabledPage));

    assert_eq!(
        panel(vec![ok.clone(), ok.clone()]).validate(),
        Err(PanelError::DuplicatePage("a".into()))
    );
    // Widget ids are unique across pages, not only within one.
    assert_eq!(
        panel(vec![
            page("a", vec![battery("w", 0, 0)]),
            page("b", vec![battery("w", 0, 0)])
        ])
        .validate(),
        Err(PanelError::DuplicateWidget {
            page: "b".into(),
            widget: "w".into()
        })
    );

    for bad in ["", "A", "a_b", "a b", &"a".repeat(33)] {
        assert_eq!(
            panel(vec![page(bad, vec![])]).validate(),
            Err(PanelError::BadPageId(bad.into())),
            "page id {bad:?}"
        );
        assert_eq!(
            check(vec![battery(bad, 0, 0)]),
            Err(PanelError::BadWidgetId {
                page: "p".into(),
                widget: bad.into()
            }),
            "widget id {bad:?}"
        );
    }
    assert_eq!(
        panel(vec![page(&"a".repeat(32), vec![])]).validate(),
        Ok(())
    );
}

#[test]
fn page_name_icon_and_widget_count_are_checked() {
    let with = |edit: &dyn Fn(&mut PanelPage)| {
        let mut p = page("p", vec![]);
        edit(&mut p);
        panel(vec![p]).validate()
    };
    let bad_name = Err(PanelError::BadPageName { page: "p".into() });
    assert_eq!(with(&|p| p.name = "  ".into()), bad_name);
    assert_eq!(with(&|p| p.name = "é".repeat(41)), bad_name);
    assert_eq!(with(&|p| p.name = "é".repeat(40)), Ok(()));
    assert_eq!(
        with(&|p| p.icon = "rocket".into()),
        Err(PanelError::BadIcon {
            page: "p".into(),
            icon: "rocket".into()
        })
    );
    for icon in PAGE_ICONS {
        assert_eq!(with(&|p| p.icon = icon.into()), Ok(()));
    }

    let grid = |n: u8| -> Vec<Widget> {
        (0..n)
            .map(|i| battery(&format!("w{i}"), (i % 6) * 2, i / 6))
            .collect()
    };
    assert_eq!(check(grid(24)), Ok(()));
    assert_eq!(
        check(grid(25)),
        Err(PanelError::TooManyWidgets {
            page: "p".into(),
            count: 25
        })
    );
}

#[test]
fn second_deck_widget_on_a_page_is_rejected() {
    let deck = |id: &str, x| widget(id, x, 0, 2, 1, deck_of(""));
    assert_eq!(
        check(vec![deck("a", 0), deck("b", 2)]),
        Err(PanelError::SecondDeck {
            page: "p".into(),
            widget: "b".into()
        })
    );
    // One per page, on as many pages as wanted.
    assert_eq!(
        panel(vec![
            page("a", vec![deck("x", 0)]),
            page("b", vec![deck("y", 0)])
        ])
        .validate(),
        Ok(())
    );
}

#[test]
fn countdown_target_and_zone_rules() {
    let countdown = |title: &str, target: &str| {
        check_kind(WidgetKind::Countdown {
            title: title.into(),
            target: target.into(),
        })
    };
    let bad_target = Err(PanelError::BadCountdownTarget {
        page: "p".into(),
        widget: "w".into(),
    });
    for target in [
        "2027-02-30T10:00",
        "2027-01-01T24:00",
        "2027-01-01",
        "2027-01-01 10:00",
        "2027-01-01T10:00:00",
        "soon",
    ] {
        assert_eq!(countdown("", target), bad_target, "{target}");
    }
    assert_eq!(countdown("", ""), Ok(()));
    assert_eq!(countdown(&"é".repeat(40), "2027-01-01T23:59"), Ok(()));
    assert_eq!(
        countdown(&"é".repeat(41), ""),
        Err(PanelError::CountdownTitleTooLong {
            page: "p".into(),
            widget: "w".into()
        })
    );

    let zone = |label: &str, tz: &str| Zone {
        label: label.into(),
        tz: tz.into(),
    };
    let world = |zones| check_kind(WidgetKind::WorldClock { zones });
    for tz in ["Asia/Ho_Chi_Minh", "Etc/GMT+7", "America/Port-au-Prince"] {
        assert_eq!(world(vec![zone("a", tz)]), Ok(()), "{tz}");
    }
    for tz in ["bad tz!", "", &"a".repeat(65)] {
        assert_eq!(
            world(vec![zone("a", tz)]),
            Err(PanelError::BadZoneId {
                page: "p".into(),
                widget: "w".into(),
                tz: tz.into()
            }),
            "{tz:?}"
        );
    }
    let bad_label = Err(PanelError::BadZoneLabel {
        page: "p".into(),
        widget: "w".into(),
    });
    assert_eq!(world(vec![zone("", "UTC")]), bad_label);
    assert_eq!(world(vec![zone(&"é".repeat(21), "UTC")]), bad_label);
    assert_eq!(world(vec![zone(&"é".repeat(20), "UTC")]), Ok(()));
    assert_eq!(world(vec![zone("a", "UTC"); 4]), Ok(()));
    assert_eq!(
        world(vec![zone("a", "UTC"); 5]),
        Err(PanelError::TooManyZones {
            page: "p".into(),
            widget: "w".into()
        })
    );
}

#[test]
fn note_length_limits() {
    let note = |title: usize, text: usize| {
        check_kind(WidgetKind::Note {
            title: "é".repeat(title),
            text: "é".repeat(text),
        })
    };
    assert_eq!(note(40, 500), Ok(()));
    assert_eq!(
        note(41, 0),
        Err(PanelError::NoteTitleTooLong {
            page: "p".into(),
            widget: "w".into()
        })
    );
    assert_eq!(
        note(0, 501),
        Err(PanelError::NoteTextTooLong {
            page: "p".into(),
            widget: "w".into()
        })
    );
}

fn deck_of(page: &str) -> WidgetKind {
    WidgetKind::Deck { page: page.into() }
}

#[test]
fn deck_widget_page_is_optional_on_the_wire() {
    assert_eq!(
        serde_json::to_value(widget("w", 0, 0, 2, 1, deck_of(""))).unwrap()["options"],
        json!({})
    );
    let office = widget("w", 0, 0, 2, 1, deck_of("office"));
    let wire = serde_json::to_value(&office).unwrap();
    assert_eq!(wire["options"], json!({"page":"office"}));
    assert_eq!(serde_json::from_value::<Widget>(wire).unwrap(), office);
    assert_eq!(check(vec![office]), Ok(()));
    assert_eq!(
        check(vec![widget("w", 0, 0, 2, 1, deck_of(&"x".repeat(64)))]),
        Ok(())
    );
    assert_eq!(
        check(vec![widget("w", 0, 0, 2, 1, deck_of(&"x".repeat(65)))]),
        Err(PanelError::DeckPageTooLong {
            page: "p".into(),
            widget: "w".into()
        })
    );
}

#[test]
fn a_new_installation_starts_with_the_default_panel() {
    let slide = |id, enabled| SlideSetting { id, enabled };
    let untouched = [SlideId::Details, SlideId::Deck, SlideId::Agenda].map(|id| slide(id, true));
    let deck = default_deck(TargetOs::Windows);
    let panel = first_run_panel(&untouched, &deck);
    assert_eq!(panel, default_panel());
    assert_eq!(panel.validate(), Ok(()));
    assert!(panel.pages.iter().all(|p| p.enabled));
    let ids: Vec<_> = panel.pages.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["home", "system", "planner", "office", "dev"]);
    // Every button grid shows a page the default deck has.
    for page in &panel.pages[3..] {
        assert_eq!(page.widgets[0].kind, deck_of(&page.id));
        assert!(deck.page(&page.id).is_some());
    }

    // Upgrades: arranged slides are kept, and a deck without the new pages gets the old one.
    let mut arranged = untouched;
    arranged[0].enabled = false;
    assert_eq!(
        first_run_panel(&arranged, &deck),
        panel_from_slides(&arranged)
    );
    let mut old_deck = deck;
    old_deck.pages.truncate(1);
    assert_eq!(
        first_run_panel(&untouched, &old_deck),
        panel_from_slides(&untouched)
    );
}

#[test]
fn panel_from_slides_keeps_order_and_flags() {
    let slide = |id, enabled| SlideSetting { id, enabled };
    let config = panel_from_slides(&[
        slide(SlideId::Agenda, true),
        slide(SlideId::Details, false),
        slide(SlideId::Deck, true),
    ]);
    assert_eq!(config.version, PANEL_VERSION);
    assert_eq!(
        config
            .pages
            .iter()
            .map(|p| (p.id.as_str(), p.enabled))
            .collect::<Vec<_>>(),
        [
            ("home", true),
            ("planner", true),
            ("system", false),
            ("deck", true)
        ]
    );
    assert_eq!(config.validate(), Ok(()));
}

#[test]
fn page_from_template_makes_ids_unique() {
    let taken: HashSet<String> = ["home", "home-clock"].map(String::from).into();
    let p = page_from_template("home", &taken).unwrap();
    assert_eq!(p.id, "home-2");
    assert!(p.widgets.iter().all(|w| !taken.contains(&w.id)));

    // A widget id that is taken gets a suffix even though the page id is free.
    let taken: HashSet<String> = ["home-clock".to_string()].into();
    let p = page_from_template("home", &taken).unwrap();
    assert_eq!(p.id, "home");
    assert_eq!(p.widgets[0].id, "home-clock-2");

    // Adding the same template twice still yields a valid panel.
    let first = page_from_template("home", &HashSet::new()).unwrap();
    let mut taken: HashSet<String> = first.widgets.iter().map(|w| w.id.clone()).collect();
    taken.insert(first.id.clone());
    let second = page_from_template("home", &taken).unwrap();
    assert_eq!(panel(vec![first, second]).validate(), Ok(()));
}
