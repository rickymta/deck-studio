//! Pomodoro timers of `timer` buttons. One entry per button id, shared by every session; the
//! end time lives here (not in a phone), so reconnecting or changing page loses nothing.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tokio::task::JoinHandle;

use crate::deck::{ActionDef, DeckConfig};
use crate::deck_store::DeckStore;
use crate::live::{LiveHub, TIMER_FLASH_TICKS, TimerView};

/// A monotonic clock in milliseconds, injectable for tests.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// The real clock: milliseconds since it was created (monotonic, immune to wall-clock jumps).
pub struct SystemClock(Instant);

impl SystemClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// A clock that moves only when told to (tests).
#[derive(Default)]
pub struct FakeClock(AtomicU64);

impl FakeClock {
    pub fn advance_ms(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy)]
enum Entry {
    Running {
        ends_at_ms: u64,
    },
    /// Finished, blinking: tick number 1..=[`TIMER_FLASH_TICKS`].
    Flashing {
        tick: u8,
    },
}

type OnFinished = Box<dyn Fn(&str) + Send + Sync>;

pub struct Timers {
    clock: Arc<dyn Clock>,
    hub: Arc<LiveHub>,
    on_finished: OnFinished,
    entries: Mutex<BTreeMap<String, Entry>>,
}

impl Timers {
    /// `on_finished(button_id)` is called once per timer that runs out.
    pub fn new(clock: Arc<dyn Clock>, hub: Arc<LiveHub>, on_finished: OnFinished) -> Self {
        Self {
            clock,
            hub,
            on_finished,
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn views(&self, entries: &BTreeMap<String, Entry>) -> BTreeMap<String, TimerView> {
        let now = self.clock.now_ms();
        entries
            .iter()
            .map(|(id, e)| {
                let v = match *e {
                    Entry::Running { ends_at_ms } => TimerView {
                        // Rounded up: a timer shows 00:01 until it is really done.
                        remaining_s: u32::try_from(ends_at_ms.saturating_sub(now).div_ceil(1000))
                            .unwrap_or(u32::MAX),
                        running: true,
                        flash: 0,
                    },
                    Entry::Flashing { tick } => TimerView {
                        remaining_s: 0,
                        running: false,
                        flash: tick,
                    },
                };
                (id.clone(), v)
            })
            .collect()
    }

    fn publish(&self, entries: &BTreeMap<String, Entry>) {
        self.hub.update_timers(self.views(entries));
    }

    /// A press on the button: idle (or blinking) starts `minutes`, running stops and resets.
    pub fn toggle(&self, id: &str, minutes: u16) {
        let mut entries = self.lock();
        if matches!(entries.get(id), Some(Entry::Running { .. })) {
            entries.remove(id);
        } else {
            let ends_at_ms = self.clock.now_ms() + u64::from(minutes) * 60_000;
            entries.insert(id.to_owned(), Entry::Running { ends_at_ms });
        }
        self.publish(&entries);
    }

    /// Advances to the clock's now: finishes timers that ran out, steps the blinking.
    /// Returns the ids that finished on this tick (their `on_finished` has been called).
    pub fn tick(&self) -> Vec<String> {
        let now = self.clock.now_ms();
        let mut finished = Vec::new();
        {
            let mut entries = self.lock();
            entries.retain(
                |_, e| !matches!(e, Entry::Flashing { tick } if *tick >= TIMER_FLASH_TICKS),
            );
            for (id, e) in entries.iter_mut() {
                match *e {
                    Entry::Running { ends_at_ms } if ends_at_ms <= now => {
                        *e = Entry::Flashing { tick: 1 };
                        finished.push(id.clone());
                    }
                    Entry::Flashing { tick } => *e = Entry::Flashing { tick: tick + 1 },
                    Entry::Running { .. } => {}
                }
            }
            self.publish(&entries);
        }
        for id in &finished {
            (self.on_finished)(id);
        }
        finished
    }

    /// The timer of `id`, if it is running or blinking.
    pub fn view(&self, id: &str) -> Option<TimerView> {
        let entries = self.lock();
        self.views(&entries).remove(id)
    }

    /// Drops the timers of buttons for which `keep` is false (the button was deleted).
    pub fn prune(&self, keep: &dyn Fn(&str) -> bool) {
        let mut entries = self.lock();
        let before = entries.len();
        entries.retain(|id, _| keep(id));
        if entries.len() != before {
            self.publish(&entries);
        }
    }

    fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    /// Ticks every second while a timer exists and drops the timers of buttons that left the
    /// deck. Must run inside a tokio runtime.
    pub fn spawn(self: &Arc<Self>, deck: Arc<DeckStore>) -> JoinHandle<()> {
        let timers = self.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(1));
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                every.tick().await;
                if timers.is_empty() {
                    continue;
                }
                let cfg = deck.get();
                timers.prune(&|id| has_timer_button(&cfg, id));
                timers.tick();
            }
        })
    }
}

fn has_timer_button(deck: &DeckConfig, id: &str) -> bool {
    deck.pages
        .iter()
        .flat_map(|p| &p.buttons)
        .any(|b| b.id == id && matches!(b.action, ActionDef::Timer { .. }))
}
