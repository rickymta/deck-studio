//! Desktop alerts: due-date reminders (checked every 30 s and on every agenda or
//! settings change) and low-phone-battery notices (from the phone's `battery` reports).
//! The rules live in `deckstudio_core::alerts`; this file keeps the fired set on disk and
//! shows the notifications. Only `spawn` and `TauriNotify` need a running Tauri app.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Datelike, Timelike};
use deckstudio_core::alerts::{
    BatteryWatch, battery_text_desktop, due_firings, local_minute, prune_fired,
};
use deckstudio_core::dashboard::DashboardEvent;
use deckstudio_core::plugins::PLANNER;
use deckstudio_core::protocol::{AlertSettings, Todo};
use deckstudio_core::server::{AgentEvent, AgentState};
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::MissedTickBehavior;

use crate::Agent;
use crate::pairing_cmd::running;

/// How often the reminder points are checked.
const TICK: Duration = Duration::from_secs(30);
/// Name shown when the phone is not in the device list any more.
const FALLBACK_NAME: &str = "your phone";
const FIRED_FILE: &str = "alerts-fired.json";
const FIRED_VERSION: u32 = 1;

/// Shows one notification.
pub trait Notify: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

#[derive(Serialize, Deserialize)]
struct FiredFile {
    version: u32,
    fired: Vec<String>,
}

/// Keys of reminder points that already fired, kept in `alerts-fired.json`.
pub struct FiredStore {
    path: PathBuf,
    fired: HashSet<String>,
}

impl FiredStore {
    /// A missing, unreadable or corrupt file starts empty (worst case: one repeat).
    pub fn load(path: PathBuf) -> Self {
        let fired = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<FiredFile>(&text).ok())
            .filter(|f| f.version == FIRED_VERSION)
            .map(|f| f.fired.into_iter().collect())
            .unwrap_or_default();
        Self { path, fired }
    }

    pub fn get(&self) -> HashSet<String> {
        self.fired.clone()
    }

    /// Replaces the set. The in-memory set changes even if the write fails, so a
    /// failing disk cannot make the same reminder fire every 30 s.
    pub fn save(&mut self, s: HashSet<String>) -> std::io::Result<()> {
        self.fired = s;
        let mut fired: Vec<String> = self.fired.iter().cloned().collect();
        fired.sort();
        let file = FiredFile {
            version: FIRED_VERSION,
            fired,
        };
        deckstudio_core::persist::write_atomic(&self.path, &file).map_err(std::io::Error::other)
    }
}

pub struct ReminderEngine {
    store: FiredStore,
}

impl ReminderEngine {
    pub fn new(store: FiredStore) -> Self {
        Self { store }
    }

    /// Fires what is due at `now` (local minutes). The fired set is written BEFORE the
    /// notifications go out, so a crash in between loses a notice rather than repeating it.
    pub fn tick(&mut self, todos: &[Todo], s: &AlertSettings, now: i64, out: &dyn Notify) {
        let fired = self.store.get();
        let firings = due_firings(todos, s, &fired, now);
        let mut next = fired.clone();
        for f in &firings {
            next.extend(f.mark.iter().cloned());
        }
        let next = prune_fired(&next, todos, s, now);
        if next != fired
            && let Err(e) = self.store.save(next)
        {
            tracing::warn!("cannot save {FIRED_FILE}: {e}");
        }
        for f in &firings {
            out.notify(&f.title, &f.body);
        }
    }
}

/// Low-battery state per phone, kept across reconnects.
#[derive(Default)]
pub struct BatteryWatches {
    by_device: HashMap<String, BatteryWatch>,
}

impl BatteryWatches {
    pub fn on_reading(
        &mut self,
        device_id: &str,
        device_name: &str,
        pct: u8,
        charging: bool,
        s: &AlertSettings,
        out: &dyn Notify,
    ) {
        let watch = self.by_device.entry(device_id.to_owned()).or_default();
        if watch.on_reading(pct, charging, s).is_some() {
            let (title, body) = battery_text_desktop(device_name, pct);
            out.notify(&title, &body);
        }
    }

    pub fn forget(&mut self, device_id: &str) {
        self.by_device.remove(device_id);
    }
}

/// Shows notifications through the OS notification centre.
pub struct TauriNotify(pub tauri::AppHandle);

impl Notify for TauriNotify {
    fn notify(&self, title: &str, body: &str) {
        if let Err(e) = self
            .0
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
        {
            tracing::warn!("cannot show notification: {e}");
        }
    }
}

/// `now` as local wall-clock minutes (the rules' time base).
fn local_now() -> i64 {
    let t = chrono::Local::now().naive_local();
    local_minute(t.year(), t.month(), t.day(), t.hour(), t.minute())
}

fn tick_now(engine: &mut ReminderEngine, state: &AgentState, out: &dyn Notify) {
    if !state.plugin_on(PLANNER) {
        return;
    }
    let dashboard = state.dashboard();
    engine.tick(&dashboard.todos(), &dashboard.alerts(), local_now(), out);
}

/// Runs the reminder loop: an immediate catch-up tick, then every 30 s and on every
/// agenda/settings change; plus the phones' battery reports.
pub fn spawn(app: tauri::AppHandle, state: AgentState, data_dir: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let out = TauriNotify(app);
        let mut engine = ReminderEngine::new(FiredStore::load(data_dir.join(FIRED_FILE)));
        let mut watches = BatteryWatches::default();
        let mut dashboard_events = state.dashboard().subscribe();
        let mut agent_events = state.subscribe();
        let mut interval = tokio::time::interval(TICK);
        interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                // The first tick completes at once: the startup catch-up.
                _ = interval.tick() => tick_now(&mut engine, &state, &out),
                event = dashboard_events.recv() => match event {
                    Ok(DashboardEvent::Agenda | DashboardEvent::Alerts)
                    | Err(RecvError::Lagged(_)) => tick_now(&mut engine, &state, &out),
                    Ok(_) => {}
                    Err(RecvError::Closed) => break,
                },
                event = agent_events.recv() => match event {
                    Ok(AgentEvent::Battery { device_id, pct, charging }) => {
                        let name = state
                            .devices()
                            .get(&device_id)
                            .map_or_else(|| FALLBACK_NAME.to_owned(), |d| d.name);
                        let settings = state.dashboard().alerts();
                        watches.on_reading(&device_id, &name, pct, charging, &settings, &out);
                    }
                    Ok(AgentEvent::Revoked(device_id)) => watches.forget(&device_id),
                    // A newer reading follows on the next battery change.
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                },
            }
        }
    });
}

#[tauri::command]
pub fn get_alerts(agent: State<'_, Agent>) -> Result<AlertSettings, String> {
    Ok(running(&agent)?.dashboard().alerts())
}

#[tauri::command]
pub fn set_alerts(agent: State<'_, Agent>, alerts: AlertSettings) -> Result<(), String> {
    running(&agent)?
        .dashboard()
        .set_alerts(alerts)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use crate::test_state::with_plugins;

    #[derive(Default)]
    struct Rec(Mutex<Vec<(String, String)>>);
    impl Notify for Rec {
        fn notify(&self, title: &str, body: &str) {
            self.0.lock().unwrap().push((title.into(), body.into()));
        }
    }
    impl Rec {
        fn count(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }

    fn todo(due: &str, time: &str) -> Todo {
        Todo {
            id: "t1".into(),
            title: "Call Anna".into(),
            note: String::new(),
            due: Some(due.into()),
            due_time: Some(time.into()),
            done: false,
            order: 0,
        }
    }

    #[test]
    fn no_reminders_while_the_planner_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_plugins(dir.path());
        let due = chrono::Local::now().naive_local() - chrono::Duration::minutes(1);
        let (day, time) = (due.format("%Y-%m-%d"), due.format("%H:%M"));
        state
            .dashboard()
            .add_todo(
                "Call Anna",
                "",
                Some(day.to_string()),
                Some(time.to_string()),
            )
            .unwrap();
        let mut e = engine(&dir);
        let out = Rec::default();
        state.enable_plugin(PLANNER, false).unwrap();
        tick_now(&mut e, &state, &out);
        assert_eq!(out.count(), 0);
        // Not lost: it comes as soon as the planner is back.
        state.enable_plugin(PLANNER, true).unwrap();
        tick_now(&mut e, &state, &out);
        assert_eq!(out.count(), 1);
    }

    fn engine(dir: &tempfile::TempDir) -> ReminderEngine {
        ReminderEngine::new(FiredStore::load(dir.path().join(FIRED_FILE)))
    }

    #[test]
    fn tick_twice_notifies_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(&dir);
        let out = Rec::default();
        let s = AlertSettings::default();
        let todos = [todo("2026-12-22", "10:00")];
        let now = local_minute(2026, 12, 22, 9, 40);
        e.tick(&todos, &s, now, &out);
        e.tick(&todos, &s, now, &out);
        assert_eq!(out.count(), 1);
        assert_eq!(out.0.lock().unwrap()[0].0, "Due in 20 min: Call Anna");
    }

    #[test]
    fn fired_store_reload_suppresses() {
        let dir = tempfile::tempdir().unwrap();
        let s = AlertSettings::default();
        let todos = [todo("2026-12-22", "10:00")];
        let now = local_minute(2026, 12, 22, 9, 40);
        let first = Rec::default();
        engine(&dir).tick(&todos, &s, now, &first);
        assert_eq!(first.count(), 1);
        let again = Rec::default();
        engine(&dir).tick(&todos, &s, now, &again);
        assert_eq!(again.count(), 0);
    }

    #[test]
    fn corrupt_fired_file_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FIRED_FILE), "{ not json").unwrap();
        let store = FiredStore::load(dir.path().join(FIRED_FILE));
        assert!(store.get().is_empty());
        let mut e = ReminderEngine::new(store);
        let out = Rec::default();
        let now = local_minute(2026, 12, 22, 9, 40);
        e.tick(
            &[todo("2026-12-22", "10:00")],
            &AlertSettings::default(),
            now,
            &out,
        );
        assert_eq!(out.count(), 1);
    }

    #[test]
    fn fired_file_has_documented_shape() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(&dir);
        let now = local_minute(2026, 12, 22, 9, 40);
        e.tick(
            &[todo("2026-12-22", "10:00")],
            &AlertSettings::default(),
            now,
            &Rec::default(),
        );
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(FIRED_FILE)).unwrap())
                .unwrap();
        assert_eq!(v["version"], 1);
        assert!(v["fired"].as_array().is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn battery_per_device_survives_reconnect() {
        let mut w = BatteryWatches::default();
        let out = Rec::default();
        let s = AlertSettings::default();
        w.on_reading("a", "Pixel", 19, false, &s, &out);
        // Disconnect + reconnect: the watch is kept, the same level does not repeat.
        w.on_reading("a", "Pixel", 19, false, &s, &out);
        assert_eq!(out.count(), 1);
        assert_eq!(out.0.lock().unwrap()[0].0, "Phone battery low: 19%");
        w.on_reading("b", "Galaxy", 19, false, &s, &out);
        assert_eq!(out.count(), 2);
        assert!(out.0.lock().unwrap()[1].1.contains("Galaxy"));
    }
}
