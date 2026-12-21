//! Ring of `StatsPoint`s kept by the agent (1 hour at 5 s per point).

use std::collections::VecDeque;

use crate::protocol::StatsPoint;

/// Milliseconds between history points.
pub const HISTORY_INTERVAL_MS: u64 = 5_000;
/// Maximum number of points kept (720 x 5 s = 1 hour).
pub const HISTORY_LEN: usize = 720;

/// Bounded ring of the most recent `HISTORY_LEN` points, oldest first.
#[derive(Debug, Clone, Default)]
pub struct History {
    points: VecDeque<StatsPoint>,
}

impl History {
    pub fn new() -> Self {
        Self {
            points: VecDeque::with_capacity(HISTORY_LEN),
        }
    }

    pub fn push(&mut self, p: StatsPoint) {
        if self.points.len() == HISTORY_LEN {
            self.points.pop_front();
        }
        self.points.push_back(p);
    }

    /// Snapshot of all points, oldest first.
    pub fn points(&self) -> Vec<StatsPoint> {
        self.points.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(t: u64) -> StatsPoint {
        StatsPoint {
            t,
            cpu_load_pct: None,
            gpu_load_pct: None,
            cpu_temp_c: None,
            gpu_temp_c: None,
            ram_pct: None,
            down_bps: None,
            up_bps: None,
        }
    }

    #[test]
    fn history_is_capped_at_720() {
        let mut h = History::new();
        for t in 0..800 {
            h.push(pt(t));
        }
        let p = h.points();
        assert_eq!(p.len(), HISTORY_LEN);
        assert_eq!(p.first().unwrap().t, 80);
        assert_eq!(p.last().unwrap().t, 799);
    }
}
