//! Stats sampler: one `SystemSource` on a dedicated thread feeds the 5 s history ring
//! always, and the live 1 s `stats` push while at least one phone is subscribed.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use deckstudio_core::history::HISTORY_INTERVAL_MS;
use deckstudio_core::monitor::MonitorFeed;
use deckstudio_core::protocol::StatsPoint;
use deckstudio_core::server::AgentState;
use deckstudio_sensors::{SensorSource, SystemSource};

/// Granularity of the sampler loop. It is also the live `stats` cadence.
pub const TICK_MS: u64 = 1000;
/// Longest the thread sleeps without looking at the shutdown flag.
const SHUTDOWN_POLL: Duration = Duration::from_millis(200);
/// `monitor` buttons get new readings at most this often.
const MONITOR_GAP_MS: u64 = 2000;

/// What is due at `elapsed_ms` since the sampler started (a multiple of [`TICK_MS`]):
/// `(history, stats)`. History is every 5 s regardless of subscribers; live stats every
/// tick, but only while someone is subscribed. Nothing is due at 0 (the CPU has no
/// load figure yet), which is why sampling starts after the first tick.
pub fn due_ticks(elapsed_ms: u64, subscribers: usize) -> (bool, bool) {
    if elapsed_ms == 0 {
        return (false, false);
    }
    (
        elapsed_ms.is_multiple_of(HISTORY_INTERVAL_MS),
        subscribers > 0,
    )
}

fn now_ms() -> u64 {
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

fn run(state: &AgentState, mut source: impl SensorSource) {
    let start = Instant::now();
    let tick = Duration::from_millis(TICK_MS);
    let mut n: u64 = 0;
    let mut feed = MonitorFeed::new(state.hub().clone(), MONITOR_GAP_MS);
    loop {
        n += 1;
        let deadline = start + tick * u32::try_from(n).unwrap_or(u32::MAX);
        if !sleep_until(state, deadline) {
            return;
        }
        // After a long suspend (laptop sleep) skip the missed ticks instead of bursting.
        n = n.max(start.elapsed().as_millis() as u64 / TICK_MS);
        let (history, stats) = due_ticks(n * TICK_MS, state.stats_subscribers());
        // The `monitor` buttons need readings whenever a phone is connected.
        let monitor = state.connected() > 0 && feed.due(n * TICK_MS);
        if !history && !stats && !monitor {
            continue;
        }
        let snapshot = source.sample(now_ms());
        if monitor {
            feed.offer(&snapshot, n * TICK_MS);
        }
        if history {
            state.push_history(StatsPoint::from_snapshot(&snapshot));
        }
        if stats {
            state.publish_stats(snapshot);
        }
    }
}

/// Starts the sampler thread; it ends by itself after `state.shutdown()`.
pub fn spawn(state: AgentState) {
    let spawned = std::thread::Builder::new()
        .name("deckstudio-sampler".into())
        .spawn(move || run(&state, SystemSource::new()));
    if let Err(e) = spawned {
        tracing::error!("cannot start the stats sampler: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampler_cadence() {
        // Nothing at t = 0.
        assert_eq!(due_ticks(0, 0), (false, false));
        assert_eq!(due_ticks(0, 3), (false, false));
        // History every 5 s, with or without subscribers.
        assert_eq!(due_ticks(5_000, 0), (true, false));
        assert_eq!(due_ticks(10_000, 0), (true, false));
        assert_eq!(due_ticks(1_000, 0), (false, false));
        assert_eq!(due_ticks(4_000, 0), (false, false));
        // Live stats every tick while subscribed.
        assert_eq!(due_ticks(1_000, 1), (false, true));
        assert_eq!(due_ticks(3_000, 2), (false, true));
        assert_eq!(due_ticks(5_000, 1), (true, true));
        // Over one minute: 12 history samples, 60 live samples.
        let ticks: Vec<_> = (1..=60).map(|n| due_ticks(n * TICK_MS, 1)).collect();
        assert_eq!(ticks.iter().filter(|t| t.0).count(), 12);
        assert_eq!(ticks.iter().filter(|t| t.1).count(), 60);
    }
}
