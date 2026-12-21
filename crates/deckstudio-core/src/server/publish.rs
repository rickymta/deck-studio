//! Server-initiated pushes: the publishing side of [`AgentState`] (see `crate::push`).

use std::collections::HashMap;
use std::sync::Arc;

use super::AgentState;
use crate::protocol::{StatsPoint, StatsSnapshot, WeatherMessage};
use crate::push::Mailbox;

impl AgentState {
    /// Number of live sessions that currently have `subscribe stats=true`.
    pub fn stats_subscribers(&self) -> usize {
        self.registry()
            .by_device
            .values()
            .flat_map(HashMap::values)
            .filter(|e| e.mailbox.is_subscribed())
            .count()
    }

    /// Hands `s` to every subscribed session. Never blocks: each session keeps only its
    /// newest unsent snapshot, so a slow phone loses old stats, not the publisher's time.
    pub fn publish_stats(&self, s: StatsSnapshot) {
        for mailbox in self.mailboxes() {
            mailbox.post_stats(&s);
        }
    }

    /// Adds a point to the shared history ring (sent to phones as they subscribe).
    pub fn push_history(&self, p: StatsPoint) {
        self.history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(p);
    }

    /// Caches `w` as the latest weather and sends it to every live session.
    pub fn publish_weather(&self, w: WeatherMessage) {
        *self
            .weather
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(w);
        for mailbox in self.mailboxes() {
            mailbox.post_weather();
        }
    }

    /// Drops the cached weather and tells every live session to forget it.
    pub fn clear_weather(&self) {
        *self
            .weather
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        for mailbox in self.mailboxes() {
            mailbox.post_weather();
        }
    }

    /// The most recently published weather, if any.
    pub fn latest_weather(&self) -> Option<WeatherMessage> {
        self.weather
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn mailboxes(&self) -> Vec<Arc<Mailbox>> {
        self.registry()
            .by_device
            .values()
            .flat_map(HashMap::values)
            .map(|e| e.mailbox.clone())
            .collect()
    }
}
