//! Background weather refresh: every 15 min (Backoff on errors) and right after the
//! saved place changes. Keeps the last good data when a refresh fails.

use std::time::Duration;

use deckstudio_core::dashboard::DashboardEvent;
use deckstudio_core::server::AgentState;
use deckstudio_weather::{Backoff, fetch_forecast};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;

use crate::dashboard_cmd::weather_payload;

/// How often the task looks at the shutdown flag while waiting.
const SHUTDOWN_POLL: Duration = Duration::from_millis(500);
/// Wait while no place is saved; a place change wakes the task sooner.
const NO_PLACE_WAIT: Duration = Duration::from_secs(900);

pub fn spawn(app: AppHandle, state: AgentState, client: reqwest::Client) {
    tauri::async_runtime::spawn(async move {
        let mut events = state.dashboard().subscribe();
        let mut backoff = Backoff::new();
        loop {
            if state.is_shutting_down() {
                return;
            }
            let wait = match state.dashboard().place() {
                None => NO_PLACE_WAIT,
                Some(place) => match fetch_forecast(&client, &place).await {
                    Ok(weather) => {
                        state.publish_weather(weather);
                        if let Err(e) = app.emit("dashboard-changed", weather_payload()) {
                            tracing::debug!("cannot emit dashboard-changed: {e}");
                        }
                        backoff.on_success()
                    }
                    Err(e) => {
                        let wait = backoff.on_error();
                        tracing::warn!("weather refresh failed (retry in {wait:?}): {e}");
                        wait
                    }
                },
            };
            let deadline = Instant::now() + wait;
            let mut poll = tokio::time::interval(SHUTDOWN_POLL);
            loop {
                tokio::select! {
                    () = tokio::time::sleep_until(deadline) => break,
                    _ = poll.tick() => {
                        if state.is_shutting_down() {
                            return;
                        }
                    }
                    event = events.recv() => match event {
                        Ok(DashboardEvent::Place) | Err(RecvError::Lagged(_)) => {
                            backoff = Backoff::new();
                            break;
                        }
                        Ok(_) => {}
                        Err(RecvError::Closed) => return,
                    },
                }
            }
        }
    });
}
