use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use deckstudio_core::live::{LiveHub, TimerView};
use deckstudio_core::timers::{FakeClock, Timers};

type Done = Arc<Mutex<Vec<String>>>;

fn setup() -> (Arc<Timers>, Arc<FakeClock>, Arc<LiveHub>, Done) {
    let clock = Arc::new(FakeClock::default());
    let hub = Arc::new(LiveHub::new());
    let done = Arc::new(Mutex::new(Vec::new()));
    let d = done.clone();
    let t = Arc::new(Timers::new(
        clock.clone(),
        hub.clone(),
        Box::new(move |id| d.lock().unwrap().push(id.to_owned())),
    ));
    (t, clock, hub, done)
}

fn secs(hub: &LiveHub, id: &str) -> Option<TimerView> {
    hub.snapshot().timers.get(id).cloned()
}

#[test]
fn timer_counts_down_and_finishes() {
    let (t, clock, hub, done) = setup();
    t.toggle("p", 1);
    assert_eq!(
        secs(&hub, "p"),
        Some(TimerView {
            remaining_s: 60,
            running: true,
            flash: 0
        })
    );
    clock.advance_ms(1_000);
    t.tick();
    assert_eq!(secs(&hub, "p").unwrap().remaining_s, 59);
    // Rounds up: 58.4 s left still shows 59.
    clock.advance_ms(600);
    t.tick();
    assert_eq!(secs(&hub, "p").unwrap().remaining_s, 59);
    clock.advance_ms(58_400);
    assert!(done.lock().unwrap().is_empty());
    t.tick();
    assert_eq!(*done.lock().unwrap(), vec!["p".to_owned()]);
    let v = secs(&hub, "p").unwrap();
    assert!(!v.running);
    assert_eq!(v.flash, 1);
    // Flashes for 10 ticks (5 on/off pairs), then idle; finished is reported once.
    for n in 2..=10 {
        t.tick();
        assert_eq!(secs(&hub, "p").unwrap().flash, n);
    }
    t.tick();
    assert_eq!(secs(&hub, "p"), None);
    t.tick();
    assert_eq!(done.lock().unwrap().len(), 1);
}

#[test]
fn timer_toggle_stops_and_resets() {
    let (t, clock, hub, done) = setup();
    t.toggle("p", 25);
    clock.advance_ms(5_000);
    t.tick();
    t.toggle("p", 25);
    assert_eq!(secs(&hub, "p"), None);
    t.toggle("p", 25);
    assert_eq!(secs(&hub, "p").unwrap().remaining_s, 25 * 60);
    assert!(done.lock().unwrap().is_empty());
}

#[test]
fn timer_state_is_per_button_and_shared() {
    // Any number of sessions read the same hub entry; there is one clock per button.
    let (t, clock, hub, _) = setup();
    t.toggle("a", 1);
    clock.advance_ms(10_000);
    t.toggle("b", 2);
    clock.advance_ms(1_000);
    t.tick();
    let snap = hub.snapshot().timers;
    assert_eq!(
        snap.iter()
            .map(|(k, v)| (k.as_str(), v.remaining_s))
            .collect::<BTreeMap<_, _>>(),
        BTreeMap::from([("a", 49), ("b", 119)])
    );
}

#[test]
fn timer_for_a_removed_button_stops() {
    let (t, _clock, hub, done) = setup();
    t.toggle("a", 1);
    t.toggle("b", 1);
    t.prune(&|id| id == "b");
    assert_eq!(secs(&hub, "a"), None);
    assert!(secs(&hub, "b").is_some());
    assert!(done.lock().unwrap().is_empty());
}
