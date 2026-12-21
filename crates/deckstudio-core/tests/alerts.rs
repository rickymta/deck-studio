use std::collections::HashSet;
use std::fs;
use std::path::Path;

use deckstudio_core::alerts::{
    BatteryAlert, BatteryWatch, ReminderKind, battery_text_desktop, battery_text_phone,
    due_firings, local_minute, next_point, parse_local, prune_fired, reminder_points,
};
use deckstudio_core::protocol::{AlertSettings, Todo};
use serde_json::Value;

fn cases() -> Value {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/fixtures/alerts.cases.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn settings(case: &Value) -> AlertSettings {
    match case.get("settings") {
        Some(v) => serde_json::from_value(v.clone()).unwrap(),
        None => AlertSettings::default(),
    }
}

fn kind_str(k: ReminderKind) -> &'static str {
    match k {
        ReminderKind::Lead => "lead",
        ReminderKind::DayBefore => "dayBefore",
        ReminderKind::DueDay => "dueDay",
    }
}

fn todo(id: &str, due: Option<&str>, due_time: Option<&str>, done: bool) -> Todo {
    Todo {
        id: id.into(),
        title: "t".into(),
        note: String::new(),
        due: due.map(Into::into),
        due_time: due_time.map(Into::into),
        done,
        order: 0,
    }
}

#[test]
fn reminder_cases_match_table() {
    let table = cases();
    let list = table["reminders"].as_array().unwrap();
    assert!(list.len() >= 25);
    for c in list {
        let name = c["name"].as_str().unwrap();
        let s = settings(c);
        let todos: Vec<Todo> = serde_json::from_value(c["todos"].clone()).unwrap();
        let fired: HashSet<String> = c["fired"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let now = parse_local(c["now"].as_str().unwrap()).expect(name);

        let got = due_firings(&todos, &s, &fired, now);
        let want = c["expect"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{name}: firing count");
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.todo_id, w["todoId"].as_str().unwrap(), "{name}: todoId");
            assert_eq!(
                kind_str(g.kind),
                w["kind"].as_str().unwrap(),
                "{name}: kind"
            );
            assert_eq!(g.title, w["title"].as_str().unwrap(), "{name}: title");
            assert_eq!(g.body, w["body"].as_str().unwrap(), "{name}: body");
            let mark: Vec<&str> = w["mark"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            assert_eq!(g.mark, mark, "{name}: mark");
        }

        let want_next = c["next"].as_str().map(|s| parse_local(s).expect(name));
        assert_eq!(
            next_point(&todos, &s, &fired, now),
            want_next,
            "{name}: next"
        );
    }
}

#[test]
fn battery_cases_match_table() {
    let table = cases();
    for c in table["battery"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let s = settings(c);
        let readings = c["readings"].as_array().unwrap();
        let expect = c["expect"].as_array().unwrap();
        assert_eq!(readings.len(), expect.len(), "{name}");
        let mut watch = BatteryWatch::default();
        for (i, (r, e)) in readings.iter().zip(expect).enumerate() {
            let pct = r[0].as_u64().unwrap() as u8;
            let charging = r[1].as_bool().unwrap();
            let got = watch.on_reading(pct, charging, &s).map(|a| match a {
                BatteryAlert::First => "first",
                BatteryAlert::Second => "second",
            });
            assert_eq!(
                got,
                e.as_str(),
                "{name}: reading #{i} ({pct}%, charging={charging})"
            );
        }
    }
}

#[test]
fn local_minute_known_values() {
    assert_eq!(local_minute(1970, 1, 1, 0, 0), 0);
    assert_eq!(local_minute(2000, 3, 1, 0, 0), 11017 * 1440);
    assert_eq!(local_minute(1969, 12, 31, 23, 59), -1);
    assert_eq!(
        local_minute(2026, 12, 23, 14, 30) - local_minute(2026, 12, 23, 0, 0),
        870
    );
    assert_eq!(
        local_minute(2028, 3, 1, 0, 0) - local_minute(2028, 2, 28, 0, 0),
        2 * 1440
    );
}

#[test]
fn parse_local_rejects_bad_input() {
    assert_eq!(
        parse_local("2026-12-23T14:30"),
        Some(local_minute(2026, 12, 23, 14, 30))
    );
    for bad in [
        "",
        "2026-12-23",
        "2026-12-23 14:30",
        "2026-12-23T24:00",
        "2026-12-23T9:05",
        "2026-02-30T10:00",
        "2026-13-01T10:00",
        "2026-12-23T14:30:00",
    ] {
        assert_eq!(parse_local(bad), None, "{bad}");
    }
}

#[test]
fn points_follow_the_todo_shape() {
    let s = AlertSettings::default();
    let p = reminder_points(&todo("a", Some("2026-12-23"), None, false), &s);
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].key, "a|2026-12-23||dayBefore");
    assert_eq!(p[0].at, local_minute(2026, 12, 22, 9, 0));
    assert_eq!(p[1].key, "a|2026-12-23||dueDay");
    assert_eq!(p[1].at, local_minute(2026, 12, 23, 9, 0));
    assert_eq!(p[1].deadline, local_minute(2026, 12, 24, 0, 0));

    let p = reminder_points(&todo("a", Some("2026-12-23"), Some("14:30"), false), &s);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].kind, ReminderKind::Lead);
    assert_eq!(p[0].at, local_minute(2026, 12, 23, 14, 0));
    assert_eq!(p[0].deadline, local_minute(2026, 12, 23, 14, 45));

    assert!(reminder_points(&todo("a", Some("2026-12-23"), None, true), &s).is_empty());
    assert!(reminder_points(&todo("a", None, None, false), &s).is_empty());
}

#[test]
fn prune_drops_gone_and_expired() {
    let s = AlertSettings::default();
    let todos = vec![todo("a", Some("2026-12-23"), None, false)];
    let fired: HashSet<String> = [
        "a|2026-12-23||dayBefore",
        "a|2026-12-23||dueDay",
        "a|2026-12-20||dueDay", // old date: no longer a current point
        "gone|2026-12-23||dueDay",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let now = local_minute(2026, 12, 23, 10, 0);
    let kept = prune_fired(&fired, &todos, &s, now);
    let want: HashSet<String> = ["a|2026-12-23||dayBefore", "a|2026-12-23||dueDay"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(kept, want);
    // Once the due day is over everything is dropped.
    let later = local_minute(2026, 12, 24, 0, 0);
    assert!(prune_fired(&fired, &todos, &s, later).is_empty());
}

#[test]
fn battery_off_still_tracks_state() {
    let off = AlertSettings {
        battery_alerts: false,
        ..AlertSettings::default()
    };
    let on = AlertSettings::default();
    let mut w = BatteryWatch::default();
    assert_eq!(w.on_reading(18, false, &off), None);
    // Turning alerts on later does not re-announce a level already passed.
    assert_eq!(w.on_reading(17, false, &on), None);
    assert_eq!(w.on_reading(9, false, &on), Some(BatteryAlert::Second));
}

#[test]
fn battery_texts() {
    assert_eq!(
        battery_text_desktop("Pixel 8", 18),
        (
            "Phone battery low: 18%".into(),
            "Plug in Pixel 8 to keep the deck running.".into()
        )
    );
    assert_eq!(
        battery_text_phone(18),
        (
            "Battery low: 18%".into(),
            "Plug in your phone to keep the deck running.".into()
        )
    );
}

fn keys(list: &[&str]) -> HashSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn prune_keeps_keys_of_done_todo_until_deadline() {
    let s = AlertSettings::default();
    let todos = vec![todo("a", Some("2026-12-23"), None, true)];
    let fired = keys(&["a|2026-12-23||dayBefore", "a|2026-12-23||dueDay"]);
    let now = local_minute(2026, 12, 23, 10, 0);
    assert_eq!(prune_fired(&fired, &todos, &s, now), fired);
    let after = local_minute(2026, 12, 24, 0, 0);
    assert!(prune_fired(&fired, &todos, &s, after).is_empty());
    // Timed: kept through the 15-min grace, dropped after.
    let timed = vec![todo("t", Some("2026-12-23"), Some("14:30"), true)];
    let f = keys(&["t|2026-12-23|14:30|lead"]);
    assert_eq!(
        prune_fired(&f, &timed, &s, local_minute(2026, 12, 23, 14, 44)),
        f
    );
    assert!(prune_fired(&f, &timed, &s, local_minute(2026, 12, 23, 14, 45)).is_empty());
}

#[test]
fn prune_keeps_keys_while_reminders_off() {
    let off = AlertSettings {
        todo_reminders: false,
        ..AlertSettings::default()
    };
    let todos = vec![todo("a", Some("2026-12-23"), None, false)];
    let fired = keys(&["a|2026-12-23||dueDay"]);
    let now = local_minute(2026, 12, 23, 10, 0);
    assert_eq!(prune_fired(&fired, &todos, &off, now), fired);
}
