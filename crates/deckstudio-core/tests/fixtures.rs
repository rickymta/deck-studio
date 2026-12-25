use std::fs;
use std::path::Path;

use deckstudio_core::deck::{TargetOs, default_deck};
use deckstudio_core::protocol::ButtonMode;
use deckstudio_core::protocol::{
    AlertSettings, ClientMessage, CpuStats, DiskStats, MediaCmd, MediaMessage, NetStats, RamStats,
    ServerMessage, StatsPoint, StatsSnapshot,
};
use serde_json::Value;

#[test]
fn every_fixture_round_trips() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/fixtures");
    let mut seen = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "crypto.vectors.json" || name == "alerts.cases.json" {
            continue; // not messages: crypto vectors (tests/crypto.rs), alert rule cases (tests/alerts.rs)
        }
        let original: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let again = if name.starts_with("client.") {
            serde_json::to_value(serde_json::from_value::<ClientMessage>(original.clone()).unwrap())
        } else if name.starts_with("server.") {
            serde_json::to_value(serde_json::from_value::<ServerMessage>(original.clone()).unwrap())
        } else {
            panic!("{name}: fixture must start with client. or server.")
        }
        .unwrap();
        assert_eq!(again, original, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 37);
}

#[test]
fn panel_fixture_holds_the_documented_pages() {
    use deckstudio_core::panel::{MetricSource, WidgetKind};
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/fixtures/server.panel.json");
    let ServerMessage::Panel(panel) =
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    else {
        panic!("server.panel.json is not a `panel` message");
    };
    let [home, deck] = panel.pages.as_slice() else {
        panic!("expected two pages, got {:?}", panel.pages);
    };
    assert_eq!((home.id.as_str(), deck.id.as_str()), ("home", "deck"));
    assert!(matches!(home.widgets[0].kind, WidgetKind::Clock { .. }));
    let net = &home.widgets[1];
    assert_eq!((net.x, net.y, net.w, net.h), (6, 0, 3, 2));
    assert_eq!(
        net.kind,
        WidgetKind::Metric {
            source: MetricSource::Net,
            chart: true
        }
    );
    let grid = &deck.widgets[0];
    assert_eq!((grid.x, grid.y, grid.w, grid.h), (0, 0, 12, 6));
    assert_eq!(
        grid.kind,
        WidgetKind::Deck {
            page: String::new()
        }
    );
}

#[test]
fn error_codes_serialize_camel_case() {
    use deckstudio_core::protocol::ErrorCode;
    for (code, s) in [
        (ErrorCode::PairingFailed, "pairingFailed"),
        (ErrorCode::UnknownDevice, "unknownDevice"),
        (ErrorCode::AuthFailed, "authFailed"),
        (ErrorCode::UnsupportedProtocol, "unsupportedProtocol"),
        (ErrorCode::HelloRequired, "helloRequired"),
    ] {
        assert_eq!(serde_json::to_value(code).unwrap(), s);
    }
}

#[test]
fn layout_buttons_carry_mode() {
    let m = default_deck(TargetOs::Windows).to_layout("main", &|_| None, &Default::default());
    let mode = |id: &str| m.buttons.iter().find(|b| b.id == id).unwrap().mode;
    assert_eq!(mode("ptt"), ButtonMode::Hold);
    assert_eq!(mode("copy"), ButtonMode::Tap);
}

#[test]
fn snapshot_point_projection() {
    let mut s = StatsSnapshot {
        t: 1,
        cpu: CpuStats {
            name: "c".into(),
            load_pct: Some(5.0),
            clock_mhz: None,
            temp_c: Some(40.0),
            power_w: None,
            voltage_v: None,
            core_load_pct: vec![],
        },
        gpu: None,
        ram: RamStats {
            used_mb: 19968,
            total_mb: 32768,
        },
        disks: Vec::<DiskStats>::new(),
        net: NetStats {
            down_bps: 7,
            up_bps: 3,
        },
    };
    let p = StatsPoint::from_snapshot(&s);
    assert!((p.ram_pct.unwrap() - 60.9).abs() < 0.1);
    assert_eq!(p.gpu_load_pct, None);
    assert_eq!(p.gpu_temp_c, None);
    assert_eq!(
        (p.t, p.cpu_load_pct, p.cpu_temp_c),
        (1, Some(5.0), Some(40.0))
    );
    assert_eq!((p.down_bps, p.up_bps), (Some(7), Some(3)));
    s.ram.total_mb = 0;
    assert_eq!(StatsPoint::from_snapshot(&s).ram_pct, None);
}

#[test]
fn press_without_page_id_still_parses() {
    for (json, id) in [
        (r#"{"type":"press","buttonId":"a"}"#, "a"),
        (r#"{"type":"release","buttonId":"a"}"#, "a"),
        (r#"{"type":"cancel","buttonId":"a"}"#, "a"),
    ] {
        let m: ClientMessage = serde_json::from_str(json).unwrap();
        match m {
            ClientMessage::Press { button_id, page_id }
            | ClientMessage::Release { button_id, page_id }
            | ClientMessage::Cancel { button_id, page_id } => {
                assert_eq!(button_id, id);
                assert_eq!(page_id, None);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            serde_json::to_string(&serde_json::from_str::<ClientMessage>(json).unwrap()).unwrap(),
            json
        );
    }
}

#[test]
fn layout_button_without_face_defaults() {
    let json = r##"{"id":"a","slot":0,"label":"A","bg":"#000000","fg":"#FFFFFF","mode":"tap"}"##;
    let b: deckstudio_core::protocol::ButtonView = serde_json::from_str(json).unwrap();
    assert_eq!(b.face, deckstudio_core::protocol::FaceView::None);
    assert!(!b.on && !b.unavailable);
}

#[test]
fn state_round_trips_with_optional_fields_omitted() {
    use deckstudio_core::protocol::ButtonState;
    let m = ServerMessage::State {
        buttons: vec![ButtonState {
            id: "rec".into(),
            on: true,
            unavailable: false,
            level: None,
            face: None,
            bg: None,
            label: None,
        }],
    };
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"type":"state","buttons":[{"id":"rec","on":true,"unavailable":false}]})
    );
    assert_eq!(serde_json::from_value::<ServerMessage>(v).unwrap(), m);
}

#[test]
fn set_level_decodes_with_and_without_page_id() {
    let m: ClientMessage =
        serde_json::from_str(r#"{"type":"setLevel","buttonId":"vol","value":42}"#).unwrap();
    assert_eq!(
        m,
        ClientMessage::SetLevel {
            button_id: "vol".into(),
            page_id: None,
            value: 42
        }
    );
    let m: ClientMessage =
        serde_json::from_str(r#"{"type":"setLevel","buttonId":"vol","pageId":"main","value":7}"#)
            .unwrap();
    assert_eq!(
        m,
        ClientMessage::SetLevel {
            button_id: "vol".into(),
            page_id: Some("main".into()),
            value: 7
        }
    );
}

#[test]
fn set_level_decodes_values_above_100() {
    // The wire type is a u8: 255 decodes and the dispatcher clamps it to 100.
    let m: ClientMessage =
        serde_json::from_str(r#"{"type":"setLevel","buttonId":"vol","value":255}"#).unwrap();
    assert_eq!(
        m,
        ClientMessage::SetLevel {
            button_id: "vol".into(),
            page_id: None,
            value: 255
        }
    );
}

#[test]
fn slider_mode_serialises_as_slider() {
    assert_eq!(serde_json::to_value(ButtonMode::Slider).unwrap(), "slider");
    assert_eq!(
        serde_json::from_str::<ButtonMode>("\"slider\"").unwrap(),
        ButtonMode::Slider
    );
}

#[test]
fn button_view_level_defaults_to_none() {
    let json = r##"{"id":"a","slot":0,"label":"A","bg":"#000000","fg":"#FFFFFF","mode":"tap"}"##;
    let b: deckstudio_core::protocol::ButtonView = serde_json::from_str(json).unwrap();
    assert_eq!(b.level, None);
    assert!(!serde_json::to_string(&b).unwrap().contains("level"));
}

#[test]
fn alert_settings_default_and_partial() {
    let d: AlertSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(d, AlertSettings::default());
    let p: AlertSettings = serde_json::from_str(r#"{"leadMinutes":5}"#).unwrap();
    assert_eq!(
        p,
        AlertSettings {
            lead_minutes: 5,
            ..AlertSettings::default()
        }
    );
}

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../protocol/fixtures")
        .join(name);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn media_none_is_exactly_the_none_flag() {
    let wire = serde_json::json!({"type":"media","none":true});
    assert_eq!(fixture("server.mediaNone.json"), wire);
    let m = ServerMessage::Media(MediaMessage::Nothing);
    assert_eq!(serde_json::to_value(&m).unwrap(), wire);
    assert_eq!(serde_json::from_value::<ServerMessage>(wire).unwrap(), m);
}

#[test]
fn media_track_is_flat_and_keeps_a_null_art() {
    let mut wire = fixture("server.media.json");
    wire["art"] = Value::Null;
    let m: ServerMessage = serde_json::from_value(wire.clone()).unwrap();
    let ServerMessage::Media(MediaMessage::Track(track)) = &m else {
        panic!("not a track: {m:?}");
    };
    assert_eq!(track.title, "Northern Lights");
    assert_eq!((track.position_ms, track.duration_ms), (83_500, 241_000));
    assert_eq!(track.art, None);
    assert_eq!(serde_json::to_value(&m).unwrap(), wire);
}

#[test]
fn procs_fixture_holds_both_lists() {
    let ServerMessage::Procs(procs) = serde_json::from_value(fixture("server.procs.json")).unwrap()
    else {
        panic!("server.procs.json is not a `procs` message");
    };
    assert_eq!(procs.by_cpu[0].name, "code.exe");
    assert_eq!(procs.by_cpu[0].cpu_pct, 12.5);
    assert_eq!(procs.by_mem[0].mem_mb, 2310);
}

#[test]
fn media_cmd_names() {
    for (cmd, name) in [
        (MediaCmd::PlayPause, "playPause"),
        (MediaCmd::Next, "next"),
        (MediaCmd::Prev, "prev"),
    ] {
        assert_eq!(
            serde_json::to_value(ClientMessage::MediaCmd { cmd }).unwrap(),
            serde_json::json!({"type":"mediaCmd","cmd":name})
        );
    }
}
