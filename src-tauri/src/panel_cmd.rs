//! Tauri commands for the page editor: the panel, the widget catalog, the page
//! templates and the live data its preview draws.
//!
//! Sampling processes is blocking work, so `preview_data` hands it to `spawn_blocking`.

use std::sync::{Arc, Mutex, PoisonError};

use deckstudio_core::panel::{PageTemplate, PanelConfig, WidgetSpec, catalog, templates};
use deckstudio_core::plugins::{HARDWARE, PLANNER};
use deckstudio_core::protocol::{
    MediaMessage, ProcsMessage, StatsPoint, StatsSnapshot, Todo, WeatherMessage,
};
use deckstudio_core::server::AgentState;
use deckstudio_sensors::{ProcessSource, SystemProcesses};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::Agent;
use crate::deck_cmd::blocking;
use crate::pairing_cmd::running;
use crate::sampler::{core_count, now_ms, procs_message};
use crate::window_shown;

/// The newest battery report of any phone.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneBattery {
    pub pct: u8,
    pub charging: bool,
}

/// Everything the widgets of the preview show; a reading nobody has yet is `null`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewData {
    pub agent_name: String,
    pub stats: Option<StatsSnapshot>,
    pub history: Vec<StatsPoint>,
    pub weather: Option<WeatherMessage>,
    pub todos: Vec<Todo>,
    pub media: Option<MediaMessage>,
    pub procs: Option<ProcsMessage>,
    pub phone_battery: Option<PhoneBattery>,
}

/// Reads the preview data. While the window is `shown` it also samples the processes and
/// tells the agent the page editor is open, so the sampler and the media task keep working
/// without a phone; for a window in the tray it only returns what is already known.
fn preview_snapshot(
    state: &AgentState,
    processes: &Mutex<impl ProcessSource>,
    shown: bool,
    now_ms: u64,
) -> PreviewData {
    if shown {
        state.touch_preview(now_ms);
    }
    let procs = (shown && state.plugin_on(HARDWARE)).then(|| {
        let samples = processes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .sample();
        procs_message(samples, core_count())
    });
    PreviewData {
        agent_name: state.agent_name().to_owned(),
        stats: state.latest_stats(),
        history: state.history_points(),
        weather: state.latest_weather(),
        // As on the phone, whose calendar marks them too.
        todos: if state.plugin_on(PLANNER) {
            state.dashboard().todos()
        } else {
            Vec::new()
        },
        media: state.latest_media(),
        procs,
        phone_battery: state
            .last_battery()
            .map(|(pct, charging)| PhoneBattery { pct, charging }),
    }
}

#[tauri::command]
pub fn get_panel(agent: State<'_, Agent>) -> Result<PanelConfig, String> {
    Ok(running(&agent)?.panel().get())
}

/// Validates, stores and pushes `panel` to the phones.
#[tauri::command]
pub fn save_panel(agent: State<'_, Agent>, panel: PanelConfig) -> Result<(), String> {
    running(&agent)?
        .panel()
        .save(panel)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn widget_catalog() -> Vec<WidgetSpec> {
    catalog()
}

#[tauri::command]
pub fn panel_templates() -> Vec<PageTemplate> {
    templates()
}

/// Polled by the page editor every 2 s; process CPU % is measured between two calls.
#[tauri::command]
pub async fn preview_data(app: AppHandle, agent: State<'_, Agent>) -> Result<PreviewData, String> {
    let state = running(&agent)?.clone();
    let processes: Arc<Mutex<SystemProcesses>> = agent.processes.clone();
    blocking(move || {
        let shown = window_shown::is_shown(&app);
        Ok(preview_snapshot(&state, &processes, shown, now_ms()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use deckstudio_core::protocol::Todo;
    use deckstudio_sensors::ProcSample;
    use serde_json::{Value, json};

    use crate::test_state::{agent_state, with_plugins};

    /// Counts how often it is asked.
    struct Counting(usize);

    impl ProcessSource for Counting {
        fn sample(&mut self) -> Vec<ProcSample> {
            self.0 += 1;
            Vec::new()
        }
    }

    #[test]
    fn a_hidden_window_neither_touches_the_preview_clock_nor_samples() {
        let dir = tempfile::tempdir().unwrap();
        let state = agent_state(dir.path());
        state.publish_media(MediaMessage::Nothing);
        let processes = Mutex::new(Counting(0));
        let now = 1_000_000;

        let hidden = preview_snapshot(&state, &processes, false, now);
        assert!(!state.preview_active(now) && !state.media_wanted(now));
        assert_eq!(processes.lock().unwrap().0, 0);
        assert_eq!(hidden.procs, None);
        // What is known anyway is still returned.
        assert_eq!(hidden.agent_name, "TEST-PC");
        assert_eq!(hidden.media, Some(MediaMessage::Nothing));

        let shown = preview_snapshot(&state, &processes, true, now);
        assert!(state.preview_active(now) && state.media_wanted(now));
        assert_eq!(processes.lock().unwrap().0, 1);
        assert!(shown.procs.is_some());
    }

    #[test]
    fn processes_are_not_read_while_the_hardware_monitor_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_plugins(dir.path());
        state.enable_plugin(HARDWARE, false).unwrap();
        let processes = Mutex::new(Counting(0));
        let shown = preview_snapshot(&state, &processes, true, 1_000_000);
        assert_eq!((processes.lock().unwrap().0, shown.procs), (0, None));
        // The other widgets of the preview still need their data.
        assert!(state.preview_active(1_000_000));
    }

    #[test]
    fn to_dos_are_left_out_while_the_planner_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_plugins(dir.path());
        state
            .dashboard()
            .add_todo("Call Anna", "", None, None)
            .unwrap();
        let processes = Mutex::new(Counting(0));
        let todos = || preview_snapshot(&state, &processes, false, 0).todos.len();
        assert_eq!(todos(), 1);
        state.enable_plugin(PLANNER, false).unwrap();
        assert_eq!(todos(), 0);
    }

    fn by<'a>(list: &'a Value, key: &str, value: &str) -> &'a Value {
        list.as_array()
            .unwrap()
            .iter()
            .find(|e| e[key] == value)
            .unwrap_or_else(|| panic!("no entry with {key}={value}"))
    }

    #[test]
    fn catalog_json_is_camel_case() {
        let j = serde_json::to_value(widget_catalog()).unwrap();
        let media = by(&j, "type", "media");
        assert_eq!(media["name"], "Now playing");
        assert_eq!(media["group"], "Media");
        assert_eq!(
            (&media["w"], &media["h"], &media["minW"], &media["minH"]),
            (&json!(6), &json!(3), &json!(4), &json!(2))
        );
        assert!(media.get("min_w").is_none() && media.get("min_h").is_none());
    }

    #[test]
    fn template_json_has_widget_options() {
        let j = serde_json::to_value(panel_templates()).unwrap();
        let home = by(&j, "id", "home");
        assert_eq!(
            (&home["name"], &home["icon"]),
            (&json!("Home"), &json!("home"))
        );
        let clock = by(&home["widgets"], "type", "clock");
        assert_eq!(
            clock["options"],
            json!({"seconds": true, "date": true, "status": true, "hour12": false})
        );
    }

    #[test]
    fn preview_json_is_camel_case() {
        let data = PreviewData {
            agent_name: "desk".into(),
            stats: None,
            history: Vec::new(),
            weather: None,
            todos: vec![Todo {
                id: "1".into(),
                title: "t".into(),
                note: String::new(),
                due: Some("2026-12-24".into()),
                due_time: Some("09:00".into()),
                done: false,
                order: 0,
            }],
            media: Some(MediaMessage::Nothing),
            procs: None,
            phone_battery: Some(PhoneBattery {
                pct: 80,
                charging: true,
            }),
        };
        let j = serde_json::to_value(&data).unwrap();
        assert_eq!(j["agentName"], "desk");
        assert_eq!(j["phoneBattery"], json!({"pct": 80, "charging": true}));
        assert_eq!(j["todos"][0]["dueTime"], "09:00");
        assert_eq!(j["media"], json!({"none": true}));
        // Missing readings are `null`, not absent.
        for key in ["stats", "weather", "procs"] {
            assert_eq!(j.get(key), Some(&Value::Null), "{key}");
        }
    }
}
