//! Background weather refresh: every 15 min (Backoff on errors) and right after the
//! saved place changes. Keeps the last good data when a refresh fails.

use std::time::Duration;

use deckstudio_core::dashboard::{DashboardEvent, SavedPlace};
use deckstudio_core::server::AgentState;
use deckstudio_weather::{Backoff, fetch_forecast};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::time::Instant;

use crate::dashboard_cmd::weather_payload;

/// How often the task looks at the shutdown flag while waiting.
const SHUTDOWN_POLL: Duration = Duration::from_millis(500);
/// Wait while no place is saved; a place change wakes the task sooner.
const NO_PLACE_WAIT: Duration = Duration::from_secs(900);

/// True when phones still hold weather for a place that is no longer the saved one
/// (cleared or changed in any field), so the agent must tell them to forget it.
fn must_clear(published: Option<&SavedPlace>, saved: Option<&SavedPlace>) -> bool {
    published.is_some() && published != saved
}

/// Whether a fetched forecast for `fetched` may still be published: the user may have
/// changed or cleared the place while the request was in flight.
fn still_wanted(fetched: &SavedPlace, saved: Option<&SavedPlace>) -> bool {
    saved == Some(fetched)
}

pub fn spawn(app: AppHandle, state: AgentState, client: reqwest::Client) {
    tauri::async_runtime::spawn(async move {
        let mut events = state.dashboard().subscribe();
        let mut backoff = Backoff::new();
        // The place whose weather phones currently hold.
        let mut published: Option<SavedPlace> = None;
        loop {
            if state.is_shutting_down() {
                return;
            }
            // Coalesce a burst of place changes into a single fetch.
            loop {
                match events.try_recv() {
                    Ok(_) | Err(TryRecvError::Lagged(_)) => {}
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Closed) => return,
                }
            }
            let saved = state.dashboard().place();
            if must_clear(published.as_ref(), saved.as_ref()) {
                state.clear_weather();
                published = None;
            }
            let wait = match saved {
                None => NO_PLACE_WAIT,
                Some(place) => match fetch_forecast(&client, &place).await {
                    Ok(weather) => {
                        if still_wanted(&place, state.dashboard().place().as_ref()) {
                            state.publish_weather(weather);
                            published = Some(place);
                            if let Err(e) = app.emit("dashboard-changed", weather_payload()) {
                                tracing::debug!("cannot emit dashboard-changed: {e}");
                            }
                            backoff.on_success()
                        } else {
                            // Changed mid-flight: refetch right away for the new place.
                            Duration::ZERO
                        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, lat: f64) -> SavedPlace {
        SavedPlace {
            name: name.into(),
            country: "VN".into(),
            lat,
            lon: 105.0,
            timezone: "Asia/Ho_Chi_Minh".into(),
        }
    }

    #[test]
    fn clears_only_when_phones_hold_a_different_place() {
        let hn = place("Hà Nội", 21.0);
        assert!(!must_clear(None, None));
        assert!(!must_clear(None, Some(&hn)));
        assert!(!must_clear(Some(&hn), Some(&hn)));
        assert!(must_clear(Some(&hn), None));
        assert!(must_clear(Some(&hn), Some(&place("Huế", 16.0))));
        assert!(must_clear(Some(&hn), Some(&place("Hà Nội", 21.5))));
    }

    #[test]
    fn stale_fetch_is_dropped() {
        let hn = place("Hà Nội", 21.0);
        assert!(still_wanted(&hn, Some(&hn)));
        assert!(!still_wanted(&hn, None));
        assert!(!still_wanted(&hn, Some(&place("Huế", 16.0))));
    }
}
