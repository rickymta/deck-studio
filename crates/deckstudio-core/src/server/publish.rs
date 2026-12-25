//! Server-initiated pushes: the publishing side of [`AgentState`] (see `crate::push`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::AgentState;
use crate::history::History;
use crate::protocol::{MediaMessage, ProcsMessage, StatsPoint, StatsSnapshot, WeatherMessage};
use crate::push::Mailbox;

/// How long after its last `touch_preview` the desktop page editor counts as open.
const PREVIEW_TTL_MS: u64 = 10_000;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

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

    /// The history ring, oldest first.
    pub fn history_points(&self) -> Vec<StatsPoint> {
        lock(&self.history).points()
    }

    /// Keeps `s` for the desktop preview; sends nothing (see [`Self::publish_stats`]).
    pub fn set_latest_stats(&self, s: StatsSnapshot) {
        *lock(&self.latest_stats) = Some(s);
    }

    pub fn latest_stats(&self) -> Option<StatsSnapshot> {
        lock(&self.latest_stats).clone()
    }

    /// Forgets the readings of the hardware: nobody takes them any more.
    pub fn clear_stats(&self) {
        *lock(&self.latest_stats) = None;
        *lock(&self.history) = History::new();
        self.hub.update_monitor(None);
    }

    /// Number of live sessions that currently have `subscribe procs=true`.
    pub fn procs_subscribers(&self) -> usize {
        self.mailboxes().iter().filter(|m| m.wants_procs()).count()
    }

    /// Hands `m` to every session subscribed to processes. Lossy like
    /// [`publish_stats`](Self::publish_stats): only the newest unsent list is kept.
    pub fn publish_procs(&self, m: ProcsMessage) {
        for mailbox in self.mailboxes() {
            mailbox.post_procs(&m);
        }
    }

    /// Caches `m` as what is playing now and sends it to every live session.
    pub fn publish_media(&self, m: MediaMessage) {
        *lock(&self.media) = Some(m);
        for mailbox in self.mailboxes() {
            mailbox.post_media();
        }
    }

    /// Forgets the cached media state: nobody keeps it up to date any more. Sessions are
    /// not told; the next login gets no `media` until something is published again.
    pub fn clear_media(&self) {
        *lock(&self.media) = None;
    }

    /// The most recently published media state; `None` until the first publish and after
    /// [`clear_media`](Self::clear_media).
    pub fn latest_media(&self) -> Option<MediaMessage> {
        lock(&self.media).clone()
    }

    /// The desktop page editor is open; it calls this again at least every 10 s.
    pub fn touch_preview(&self, now_ms: u64) {
        *lock(&self.preview_touched) = Some(now_ms);
    }

    /// Whether the desktop page editor called `touch_preview` less than 10 s ago.
    pub fn preview_active(&self, now_ms: u64) -> bool {
        lock(&self.preview_touched).is_some_and(|t| now_ms.saturating_sub(t) < PREVIEW_TTL_MS)
    }

    /// Whether anyone looks at media: the page editor is open, or a session is connected
    /// and an enabled page has a `media` widget.
    pub fn media_wanted(&self, now_ms: u64) -> bool {
        self.preview_active(now_ms) || (self.connected() > 0 && self.panel.uses("media"))
    }

    pub(super) fn set_last_battery(&self, pct: u8, charging: bool) {
        *lock(&self.battery) = Some((pct, charging));
    }

    /// The newest `battery` report of any phone: (pct, charging).
    pub fn last_battery(&self) -> Option<(u8, bool)> {
        *lock(&self.battery)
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
