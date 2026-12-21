//! Tauri commands for the Dashboard section: weather place, slides and to-dos.

use deckstudio_core::dashboard::{DashboardEvent, SavedPlace, SlideSetting};
use deckstudio_core::protocol::{Todo, WeatherMessage};
use deckstudio_weather::{PlaceCandidate, search_places as geocode};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::State;

use crate::Agent;
use crate::pairing_cmd::running;

/// A geocoding match shown in the city picker; converts straight into a `SavedPlace`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceView {
    pub name: String,
    pub country: String,
    pub admin1: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}

impl From<PlaceCandidate> for PlaceView {
    fn from(c: PlaceCandidate) -> Self {
        Self {
            name: c.name,
            country: c.country,
            admin1: c.admin1,
            lat: c.lat,
            lon: c.lon,
            timezone: c.timezone,
        }
    }
}

/// Payload of the `dashboard-changed` event for a store event.
pub fn event_payload(event: &DashboardEvent) -> Value {
    let kind = match event {
        DashboardEvent::Agenda => "agenda",
        DashboardEvent::Slides => "slides",
        DashboardEvent::Place => "place",
        DashboardEvent::Alerts => "alerts",
    };
    json!({ "kind": kind })
}

/// Payload of `dashboard-changed` after a successful weather refresh.
pub fn weather_payload() -> Value {
    json!({ "kind": "weather" })
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn search_places(
    agent: State<'_, Agent>,
    query: String,
    language: Option<String>,
) -> Result<Vec<PlaceView>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let client = agent
        .http
        .clone()
        .ok_or("The HTTP client is not available.")?;
    geocode(&client, query, language.as_deref().unwrap_or("en"))
        .await
        .map(|v| v.into_iter().map(PlaceView::from).collect())
        .map_err(err)
}

#[tauri::command]
pub fn set_place(agent: State<'_, Agent>, place: Option<SavedPlace>) -> Result<(), String> {
    running(&agent)?.dashboard().set_place(place).map_err(err)
}

#[tauri::command]
pub fn get_place(agent: State<'_, Agent>) -> Result<Option<SavedPlace>, String> {
    Ok(running(&agent)?.dashboard().place())
}

/// Latest cached forecast, only if it belongs to the currently saved place.
#[tauri::command]
pub fn weather_now(agent: State<'_, Agent>) -> Result<Option<WeatherMessage>, String> {
    let state = running(&agent)?;
    let Some(place) = state.dashboard().place() else {
        return Ok(None);
    };
    Ok(state
        .latest_weather()
        .filter(|w| w.place.name == place.name && w.place.country == place.country))
}

#[tauri::command]
pub fn list_todos(agent: State<'_, Agent>) -> Result<Vec<Todo>, String> {
    Ok(running(&agent)?.dashboard().todos())
}

#[tauri::command]
pub fn add_todo(
    agent: State<'_, Agent>,
    title: String,
    note: String,
    due: Option<String>,
    due_time: Option<String>,
) -> Result<Todo, String> {
    running(&agent)?
        .dashboard()
        .add_todo(&title, &note, due, due_time)
        .map_err(err)
}

#[tauri::command]
pub fn update_todo(
    agent: State<'_, Agent>,
    id: String,
    title: String,
    note: String,
    due: Option<String>,
    due_time: Option<String>,
) -> Result<Todo, String> {
    running(&agent)?
        .dashboard()
        .update_todo(&id, &title, &note, due, due_time)
        .map_err(err)
}

#[tauri::command]
pub fn set_todo_done(agent: State<'_, Agent>, id: String, done: bool) -> Result<(), String> {
    running(&agent)?
        .dashboard()
        .set_done(&id, done)
        .map_err(err)
}

#[tauri::command]
pub fn remove_todo(agent: State<'_, Agent>, id: String) -> Result<(), String> {
    running(&agent)?.dashboard().remove_todo(&id).map_err(err)
}

#[tauri::command]
pub fn reorder_todos(agent: State<'_, Agent>, ids: Vec<String>) -> Result<(), String> {
    running(&agent)?
        .dashboard()
        .reorder_todos(&ids)
        .map_err(err)
}

#[tauri::command]
pub fn get_slides(agent: State<'_, Agent>) -> Result<Vec<SlideSetting>, String> {
    Ok(running(&agent)?.dashboard().slides())
}

#[tauri::command]
pub fn set_slides(agent: State<'_, Agent>, slides: Vec<SlideSetting>) -> Result<(), String> {
    running(&agent)?.dashboard().set_slides(slides).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_kind_payload_is_camel_case() {
        assert_eq!(
            event_payload(&DashboardEvent::Agenda),
            json!({"kind": "agenda"})
        );
        assert_eq!(
            event_payload(&DashboardEvent::Slides),
            json!({"kind": "slides"})
        );
        assert_eq!(
            event_payload(&DashboardEvent::Place),
            json!({"kind": "place"})
        );
        assert_eq!(
            event_payload(&DashboardEvent::Alerts),
            json!({"kind": "alerts"})
        );
        assert_eq!(weather_payload(), json!({"kind": "weather"}));
    }

    #[test]
    fn place_view_is_camel_case_and_round_trips_to_saved_place() {
        let v = PlaceView::from(PlaceCandidate {
            name: "Hà Nội".into(),
            country: "Việt Nam".into(),
            admin1: Some("Hà Nội".into()),
            lat: 21.0,
            lon: 105.8,
            timezone: "Asia/Bangkok".into(),
        });
        let j = serde_json::to_value(&v).unwrap();
        assert_eq!(j["admin1"], "Hà Nội");
        assert_eq!(j["timezone"], "Asia/Bangkok");
        let saved: SavedPlace = serde_json::from_value(j).unwrap();
        assert_eq!(saved.name, "Hà Nội");
    }
}
