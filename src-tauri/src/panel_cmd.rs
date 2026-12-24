//! Tauri commands for the page editor: the panel, the widget catalog, the page
//! templates and the live data its preview draws.
//!
//! Sampling processes is blocking work, so `preview_data` hands it to `spawn_blocking`.

use std::sync::{Arc, Mutex, PoisonError};

use deckstudio_core::panel::{PageTemplate, PanelConfig, WidgetSpec, catalog, templates};
use deckstudio_core::protocol::{
    MediaMessage, ProcsMessage, StatsPoint, StatsSnapshot, Todo, WeatherMessage,
};
use deckstudio_core::server::AgentState;
use deckstudio_sensors::{ProcessSource, SystemProcesses};
use serde::Serialize;
use tauri::State;

use crate::Agent;
use crate::deck_cmd::blocking;
use crate::pairing_cmd::running;
use crate::sampler::{core_count, now_ms, procs_message};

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

/// Reads the preview data and tells the agent the page editor is open, so the sampler
/// and the media task keep working without a phone.
fn preview_snapshot(state: &AgentState, processes: &Mutex<SystemProcesses>) -> PreviewData {
    state.touch_preview(now_ms());
    let samples = processes
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .sample();
    PreviewData {
        agent_name: state.agent_name().to_owned(),
        stats: state.latest_stats(),
        history: state.history_points(),
        weather: state.latest_weather(),
        todos: state.dashboard().todos(),
        media: state.latest_media(),
        procs: Some(procs_message(samples, core_count())),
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
pub async fn preview_data(agent: State<'_, Agent>) -> Result<PreviewData, String> {
    let state = running(&agent)?.clone();
    let processes: Arc<Mutex<SystemProcesses>> = agent.processes.clone();
    blocking(move || Ok(preview_snapshot(&state, &processes))).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use deckstudio_core::protocol::Todo;
    use serde_json::{Value, json};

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
