//! Per-session mailbox for server-initiated messages (stats, weather).
//!
//! Design: nothing here owns a socket or a cipher. Publishers (the sensor sampler, the
//! weather service) only drop data into a session's [`Mailbox`] and wake it; the session's
//! own loop is the single writer that seals and sends, so frame order and the s2c cipher
//! counter are never touched from two tasks.
//!
//! * `stats` is **lossy, latest wins**: one slot, a newer snapshot overwrites an unsent one.
//!   A slow phone therefore costs one snapshot of memory and never blocks the publisher.
//! * `weather` is **lossless by state, not by message**: only a "dirty" flag is stored; the
//!   session sends whatever the newest cached weather is when it gets to it.
//! * `slides`/`agenda` are not here: each session subscribes to the `DashboardStore`
//!   broadcast itself and re-reads current state on every event (a lagged receiver just
//!   resends both), so they cannot be lost either.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use tokio::sync::Notify;

use crate::protocol::StatsSnapshot;

#[derive(Default)]
pub(crate) struct Mailbox {
    subscribed: AtomicBool,
    weather: AtomicBool,
    stats: Mutex<Option<StatsSnapshot>>,
    notify: Notify,
}

impl Mailbox {
    pub(crate) fn is_subscribed(&self) -> bool {
        self.subscribed.load(Ordering::SeqCst)
    }

    /// Sets the `subscribe stats` state; returns the previous value.
    pub(crate) fn set_subscribed(&self, on: bool) -> bool {
        let prev = self.subscribed.swap(on, Ordering::SeqCst);
        if !on {
            *self.slot() = None;
        }
        prev
    }

    /// Stores `s` as the next stats push (replacing an unsent one) if subscribed.
    pub(crate) fn post_stats(&self, s: &StatsSnapshot) {
        if self.is_subscribed() {
            *self.slot() = Some(s.clone());
            self.notify.notify_one();
        }
    }

    pub(crate) fn post_weather(&self) {
        self.weather.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    pub(crate) fn take_stats(&self) -> Option<StatsSnapshot> {
        if self.is_subscribed() {
            self.slot().take()
        } else {
            None
        }
    }

    pub(crate) fn take_weather(&self) -> bool {
        self.weather.swap(false, Ordering::SeqCst)
    }

    pub(crate) async fn notified(&self) {
        self.notify.notified().await;
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<StatsSnapshot>> {
        self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
