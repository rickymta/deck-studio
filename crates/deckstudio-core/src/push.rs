//! Per-session mailbox for server-initiated messages (stats, processes, media, weather).
//!
//! Design: nothing here owns a socket or a cipher. Publishers (the samplers, the media
//! watcher, the weather service) only drop data into a session's [`Mailbox`] and wake it;
//! the session's own loop is the single writer that seals and sends, so frame order and the
//! s2c cipher counter are never touched from two tasks.
//!
//! * `stats` and `procs` are **lossy, latest wins**: one slot each, a newer snapshot
//!   overwrites an unsent one. A slow phone therefore costs one snapshot of memory and never
//!   blocks the publisher.
//! * `weather` is **lossless by state, not by message**: only a "dirty" flag is stored; the
//!   session sends whatever the newest cached weather is when it gets to it (or
//!   `weatherClear` when there is none). `media` works the same way.
//! * A failed `mediaCmd` is a flag too: the key is pressed off the session loop, which then
//!   reports the failure.
//! * `slides`/`agenda` are not here: each session subscribes to the `DashboardStore`
//!   broadcast itself and re-reads current state on every event (a lagged receiver just
//!   resends both), so they cannot be lost either.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;
use tokio::sync::Notify;

use crate::protocol::{ProcsMessage, StatsSnapshot};

/// Most plugin messages kept for a phone that does not read; then the oldest are lost.
const MAX_PLUGIN_MESSAGES: usize = 64;

/// A push the phone can switch on and off; keeps only the newest unsent value.
struct Slot<T> {
    on: AtomicBool,
    value: Mutex<Option<T>>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            on: AtomicBool::new(false),
            value: Mutex::new(None),
        }
    }
}

impl<T: Clone> Slot<T> {
    fn is_on(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    /// Returns the previous state.
    fn set(&self, on: bool) -> bool {
        let prev = self.on.swap(on, Ordering::SeqCst);
        // Clear on both edges: no stale sample after off, none carried into a re-subscribe.
        if !on || !prev {
            *self.value() = None;
        }
        prev
    }

    /// Replaces an unsent value; false (nothing stored) when switched off.
    fn post(&self, v: &T) -> bool {
        let on = self.is_on();
        if on {
            *self.value() = Some(v.clone());
        }
        on
    }

    fn take(&self) -> Option<T> {
        if self.is_on() {
            self.value().take()
        } else {
            None
        }
    }

    fn value(&self) -> MutexGuard<'_, Option<T>> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Default)]
pub(crate) struct Mailbox {
    stats: Slot<StatsSnapshot>,
    procs: Slot<ProcsMessage>,
    weather: AtomicBool,
    media: AtomicBool,
    media_failed: AtomicBool,
    speaker_start: AtomicBool,
    /// From plugins: (plugin, data), oldest first.
    plugin_messages: Mutex<VecDeque<(String, Value)>>,
    notify: Notify,
}

impl Mailbox {
    pub(crate) fn is_subscribed(&self) -> bool {
        self.stats.is_on()
    }

    pub(crate) fn wants_procs(&self) -> bool {
        self.procs.is_on()
    }

    /// Sets the `subscribe stats` state; returns the previous value.
    pub(crate) fn set_subscribed(&self, on: bool) -> bool {
        self.stats.set(on)
    }

    /// Sets the `subscribe procs` state.
    pub(crate) fn set_procs(&self, on: bool) {
        self.procs.set(on);
    }

    /// Stores `s` as the next stats push (replacing an unsent one) if subscribed.
    pub(crate) fn post_stats(&self, s: &StatsSnapshot) {
        if self.stats.post(s) {
            self.notify.notify_one();
        }
    }

    /// Stores `m` as the next process list (replacing an unsent one) if subscribed.
    pub(crate) fn post_procs(&self, m: &ProcsMessage) {
        if self.procs.post(m) {
            self.notify.notify_one();
        }
    }

    pub(crate) fn post_media(&self) {
        self.media.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    /// A `mediaCmd` of this session could not be carried out.
    pub(crate) fn post_media_failed(&self) {
        self.media_failed.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    pub(crate) fn post_speaker_start(&self) {
        self.speaker_start.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    pub(crate) fn post_plugin_message(&self, plugin: &str, data: Value) {
        let mut waiting = self.plugin_messages();
        if waiting.len() == MAX_PLUGIN_MESSAGES {
            waiting.pop_front();
        }
        waiting.push_back((plugin.to_owned(), data));
        drop(waiting);
        self.notify.notify_one();
    }

    fn plugin_messages(&self) -> MutexGuard<'_, VecDeque<(String, Value)>> {
        self.plugin_messages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn post_weather(&self) {
        self.weather.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    pub(crate) fn take_stats(&self) -> Option<StatsSnapshot> {
        self.stats.take()
    }

    pub(crate) fn take_procs(&self) -> Option<ProcsMessage> {
        self.procs.take()
    }

    pub(crate) fn take_media(&self) -> bool {
        self.media.swap(false, Ordering::SeqCst)
    }

    pub(crate) fn take_media_failed(&self) -> bool {
        self.media_failed.swap(false, Ordering::SeqCst)
    }

    pub(crate) fn take_speaker_start(&self) -> bool {
        self.speaker_start.swap(false, Ordering::SeqCst)
    }

    pub(crate) fn take_plugin_messages(&self) -> VecDeque<(String, Value)> {
        std::mem::take(&mut *self.plugin_messages())
    }

    pub(crate) fn take_weather(&self) -> bool {
        self.weather.swap(false, Ordering::SeqCst)
    }

    pub(crate) async fn notified(&self) {
        self.notify.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{CpuStats, NetStats, RamStats};

    fn snap(t: u64) -> StatsSnapshot {
        StatsSnapshot {
            t,
            cpu: CpuStats {
                name: "c".into(),
                load_pct: None,
                clock_mhz: None,
                temp_c: None,
                power_w: None,
                voltage_v: None,
                core_load_pct: vec![],
            },
            gpu: None,
            ram: RamStats {
                used_mb: 1,
                total_mb: 2,
            },
            disks: vec![],
            net: NetStats {
                down_bps: 0,
                up_bps: 0,
            },
        }
    }

    #[test]
    fn resubscribe_edge_drops_a_stale_sample() {
        let m = Mailbox::default();
        // A sample that slipped in while unsubscribed (publisher raced the off edge).
        *m.stats.value() = Some(snap(1));
        assert!(!m.set_subscribed(true));
        assert!(m.take_stats().is_none());
        m.post_stats(&snap(2));
        assert!(m.set_subscribed(true), "already on: no edge");
        assert_eq!(m.take_stats().unwrap().t, 2, "no clear without an edge");
    }
}
