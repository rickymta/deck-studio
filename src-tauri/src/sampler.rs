//! Stats sampler: one `SystemSource` on a dedicated thread feeds the 5 s history ring
//! always, the live 1 s `stats` push while at least one phone is subscribed, and the
//! desktop preview while the page editor is open. The same thread lists the top
//! processes every 2 s while a phone asks for them.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use deckstudio_core::history::HISTORY_INTERVAL_MS;
use deckstudio_core::monitor::MonitorFeed;
use deckstudio_core::plugins::HARDWARE;
use deckstudio_core::protocol::{ProcEntry, ProcsMessage, StatsPoint};
use deckstudio_core::server::AgentState;
use deckstudio_sensors::{
    ProcSample, ProcessSource, SensorSource, SystemProcesses, SystemSource, rank,
};

/// Granularity of the sampler loop. It is also the live `stats` cadence.
pub const TICK_MS: u64 = 1000;
/// Longest the thread sleeps without looking at the shutdown flag.
const SHUTDOWN_POLL: Duration = Duration::from_millis(200);
/// `monitor` buttons get new readings at most this often.
const MONITOR_GAP_MS: u64 = 2000;
/// The `procs` push cadence.
const PROCS_GAP_MS: u64 = 2000;
/// Entries per list in a `procs` message.
const PROCS_TOP: usize = 10;

/// What is due at `elapsed_ms` since the sampler started (a multiple of [`TICK_MS`]):
/// `(history, stats, procs, sample_for_preview)`. History is every 5 s regardless of
/// subscribers; live stats every tick and processes every [`PROCS_GAP_MS`], each only
/// while someone is subscribed to it; a preview sample every tick while `preview` (the
/// page editor is open). Nothing is due at 0 (the CPU has no load figure yet), which is
/// why sampling starts after the first tick.
pub fn due_ticks(
    elapsed_ms: u64,
    stats_subscribers: usize,
    procs_subscribers: usize,
    preview: bool,
) -> (bool, bool, bool, bool) {
    if elapsed_ms == 0 {
        return (false, false, false, false);
    }
    (
        elapsed_ms.is_multiple_of(HISTORY_INTERVAL_MS),
        stats_subscribers > 0,
        procs_subscribers > 0 && elapsed_ms.is_multiple_of(PROCS_GAP_MS),
        preview,
    )
}

/// The `procs` message for one round of process samples.
pub(crate) fn procs_message(samples: Vec<ProcSample>, cores: usize) -> ProcsMessage {
    let entries = |list: Vec<ProcSample>| {
        list.into_iter()
            .map(|p| ProcEntry {
                name: p.name,
                cpu_pct: p.cpu_pct,
                mem_mb: p.mem_mb,
            })
            .collect()
    };
    let (by_cpu, by_mem) = rank(samples, cores, PROCS_TOP);
    ProcsMessage {
        by_cpu: entries(by_cpu),
        by_mem: entries(by_mem),
    }
}

/// How many cores process CPU % is divided by.
pub(crate) fn core_count() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Sleeps until `deadline`, waking early (returning `false`) when the agent shuts down.
fn sleep_until(state: &AgentState, deadline: Instant) -> bool {
    loop {
        if state.is_shutting_down() {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        std::thread::sleep((deadline - now).min(SHUTDOWN_POLL));
    }
}

struct Sampler<S, P> {
    source: S,
    processes: P,
    cores: usize,
    feed: MonitorFeed,
    /// The plugin was on at the last tick.
    on: bool,
}

impl<S: SensorSource, P: ProcessSource> Sampler<S, P> {
    fn new(state: &AgentState, source: S, processes: P) -> Self {
        Self {
            source,
            processes,
            cores: core_count(),
            feed: MonitorFeed::new(state.hub().clone(), MONITOR_GAP_MS),
            on: true,
        }
    }

    /// `ms` counts from the start of the sampler.
    fn tick(&mut self, state: &AgentState, ms: u64) {
        let on = state.plugin_on(HARDWARE);
        if !on {
            if self.on {
                state.clear_stats();
            }
            self.on = false;
            return;
        }
        self.on = true;
        let (history, stats, procs, preview) = due_ticks(
            ms,
            state.stats_subscribers(),
            state.procs_subscribers(),
            state.preview_active(now_ms()),
        );
        // The `monitor` buttons need readings whenever a phone is connected.
        let monitor = state.connected() > 0 && self.feed.due(ms);
        if procs {
            state.publish_procs(procs_message(self.processes.sample(), self.cores));
        }
        if !history && !stats && !monitor && !preview {
            return;
        }
        let snapshot = self.source.sample(now_ms());
        state.set_latest_stats(snapshot.clone());
        if monitor {
            self.feed.offer(&snapshot, ms);
        }
        if history {
            state.push_history(StatsPoint::from_snapshot(&snapshot));
        }
        if stats {
            state.publish_stats(snapshot);
        }
    }
}

fn run(state: &AgentState, source: impl SensorSource, processes: impl ProcessSource) {
    let start = Instant::now();
    let tick = Duration::from_millis(TICK_MS);
    let mut n: u64 = 0;
    let mut sampler = Sampler::new(state, source, processes);
    loop {
        n += 1;
        let deadline = start + tick * u32::try_from(n).unwrap_or(u32::MAX);
        if !sleep_until(state, deadline) {
            return;
        }
        // After a long suspend (laptop sleep) skip the missed ticks instead of bursting.
        n = n.max(start.elapsed().as_millis() as u64 / TICK_MS);
        sampler.tick(state, n * TICK_MS);
    }
}

/// Starts the sampler thread; it ends by itself after `state.shutdown()`.
pub fn spawn(state: AgentState) {
    let spawned = std::thread::Builder::new()
        .name("deckstudio-sampler".into())
        .spawn(move || run(&state, SystemSource::new(), SystemProcesses::new()));
    if let Err(e) = spawned {
        tracing::error!("cannot start the stats sampler: {e}");
    }
}

#[cfg(test)]
mod tests {
    use deckstudio_core::monitor::MonitorReadings;
    use deckstudio_core::protocol::StatsSnapshot;

    use super::*;
    use crate::test_state::with_plugins;

    #[test]
    fn procs_message_is_ranked_and_capped_at_ten_per_list() {
        let samples = (0..15u8)
            .map(|i| ProcSample {
                name: format!("p{i:02}"),
                cpu_pct: f32::from(i) * 4.0,
                mem_mb: 100 - u64::from(i),
            })
            .collect();
        let m = procs_message(samples, 4);
        assert_eq!((m.by_cpu.len(), m.by_mem.len()), (10, 10));
        assert_eq!(
            m.by_cpu[0],
            ProcEntry {
                name: "p14".into(),
                cpu_pct: 14.0,
                mem_mb: 86,
            }
        );
        assert_eq!(m.by_mem[0].name, "p00");
    }

    /// Counts how often it is asked.
    #[derive(Default)]
    struct Counting(usize);

    impl SensorSource for Counting {
        fn sample(&mut self, now_ms: u64) -> StatsSnapshot {
            self.0 += 1;
            serde_json::from_value(serde_json::json!({
                "t": now_ms,
                "cpu": { "name": "cpu", "loadPct": 10.0, "clockMHz": null, "tempC": null,
                         "powerW": null, "voltageV": null, "coreLoadPct": [] },
                "gpu": null,
                "ram": { "usedMB": 1, "totalMB": 2 },
                "disks": [],
                "net": { "downBps": 0, "upBps": 0 },
            }))
            .unwrap()
        }
    }

    impl ProcessSource for Counting {
        fn sample(&mut self) -> Vec<ProcSample> {
            Vec::new()
        }
    }

    #[test]
    fn nothing_is_read_while_the_plugin_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let state = with_plugins(dir.path());
        let mut sampler = Sampler::new(&state, Counting::default(), Counting::default());
        sampler.tick(&state, HISTORY_INTERVAL_MS);
        assert_eq!(sampler.source.0, 1);
        assert_eq!(state.history_points().len(), 1);
        let reading = MonitorReadings::from_stats(&state.latest_stats().unwrap());
        state.hub().update_monitor(Some(reading));

        state.enable_plugin(HARDWARE, false).unwrap();
        sampler.tick(&state, 2 * HISTORY_INTERVAL_MS);
        sampler.tick(&state, 3 * HISTORY_INTERVAL_MS);
        assert_eq!(sampler.source.0, 1);
        assert!(state.history_points().is_empty());
        assert_eq!(state.latest_stats(), None);
        assert_eq!(state.hub().snapshot().monitor, None);

        state.enable_plugin(HARDWARE, true).unwrap();
        sampler.tick(&state, 4 * HISTORY_INTERVAL_MS);
        assert_eq!(sampler.source.0, 2);
        assert_eq!(state.history_points().len(), 1);
    }

    #[test]
    fn sampler_cadence() {
        // Nothing at t = 0.
        assert_eq!(due_ticks(0, 0, 0, false), (false, false, false, false));
        assert_eq!(due_ticks(0, 3, 3, true), (false, false, false, false));
        // History every 5 s, with or without subscribers.
        assert_eq!(due_ticks(5_000, 0, 0, false), (true, false, false, false));
        assert_eq!(due_ticks(10_000, 0, 0, false), (true, false, false, false));
        assert_eq!(due_ticks(1_000, 0, 0, false), (false, false, false, false));
        assert_eq!(due_ticks(4_000, 0, 0, false), (false, false, false, false));
        // Live stats every tick while subscribed.
        assert_eq!(due_ticks(1_000, 1, 0, false), (false, true, false, false));
        assert_eq!(due_ticks(3_000, 2, 0, false), (false, true, false, false));
        assert_eq!(due_ticks(5_000, 1, 0, false), (true, true, false, false));
        // Over one minute: 12 history samples, 60 live samples.
        let ticks: Vec<_> = (1..=60)
            .map(|n| due_ticks(n * TICK_MS, 1, 0, false))
            .collect();
        assert_eq!(ticks.iter().filter(|t| t.0).count(), 12);
        assert_eq!(ticks.iter().filter(|t| t.1).count(), 60);
        assert_eq!(ticks.iter().filter(|t| t.2 || t.3).count(), 0);
        // Processes every second tick, only with a procs subscriber.
        assert!(!due_ticks(1_000, 0, 1, false).2);
        assert!(due_ticks(2_000, 0, 1, false).2);
        assert!(!due_ticks(3_000, 0, 1, false).2);
        assert!(due_ticks(4_000, 0, 1, false).2);
        assert!(!due_ticks(2_000, 1, 0, false).2);
        assert!(!due_ticks(4_000, 1, 0, false).2);
        // The open page editor: a sample every tick, but nothing is pushed to phones.
        for n in 1..=10 {
            let (_, stats, procs, preview) = due_ticks(n * TICK_MS, 0, 0, true);
            assert!(preview && !stats && !procs, "tick {n}");
        }
    }
}
