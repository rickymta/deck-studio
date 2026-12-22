//! The `monitor` buttons: rounded readings of the computer's load and the labels shown on
//! the buttons.

use std::sync::Arc;

use crate::deck::Metric;
use crate::live::LiveHub;
use crate::protocol::StatsSnapshot;

/// Granularity of the network readings: 0.1 Mbps, in bits per second.
const NET_STEP_BPS: u64 = 100_000;

/// The readings a `monitor` button can show, already rounded to what its label shows, so
/// the hub only changes (and phones are only told) when a visible number changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonitorReadings {
    pub cpu_pct: Option<u8>,
    pub ram_pct: Option<u8>,
    /// `None` without a GPU or without a load reading (NVML missing).
    pub gpu_pct: Option<u8>,
    /// Bits per second, a multiple of 0.1 Mbps.
    pub down_bps: u64,
    pub up_bps: u64,
}

fn pct(v: f32) -> u8 {
    v.round().clamp(0.0, 100.0) as u8
}

/// Bytes per second -> bits per second rounded to 0.1 Mbps.
fn net_bits(bytes_per_s: u64) -> u64 {
    let bits = u128::from(bytes_per_s) * 8;
    let step = u128::from(NET_STEP_BPS);
    ((bits + step / 2) / step * step).min(u128::from(u64::MAX)) as u64
}

impl MonitorReadings {
    pub fn from_stats(s: &StatsSnapshot) -> Self {
        Self {
            cpu_pct: s.cpu.load_pct.map(pct),
            ram_pct: (s.ram.total_mb > 0)
                .then(|| pct((s.ram.used_mb as f64 / s.ram.total_mb as f64 * 100.0) as f32)),
            gpu_pct: s.gpu.as_ref().and_then(|g| g.load_pct).map(pct),
            down_bps: net_bits(s.net.down_bps),
            up_bps: net_bits(s.net.up_bps),
        }
    }
}

fn pct_text(name: &str, v: Option<u8>) -> String {
    v.map_or_else(|| format!("{name} —"), |v| format!("{name} {v}%"))
}

fn mbps(bps: u64) -> String {
    let tenths = bps / NET_STEP_BPS;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Pure: the text on a `monitor` button, e.g. `CPU 37%` or `↓2.1 ↑0.3 Mbps`.
pub fn monitor_label(metric: Metric, m: &MonitorReadings) -> String {
    match metric {
        Metric::Cpu => pct_text("CPU", m.cpu_pct),
        Metric::Ram => pct_text("RAM", m.ram_pct),
        Metric::Gpu => pct_text("GPU", m.gpu_pct),
        Metric::Net => format!("↓{} ↑{} Mbps", mbps(m.down_bps), mbps(m.up_bps)),
    }
}

/// Feeds sampler snapshots into the hub, at most once per `min_gap_ms`.
pub struct MonitorFeed {
    hub: Arc<LiveHub>,
    min_gap_ms: u64,
    last_ms: Option<u64>,
}

impl MonitorFeed {
    pub fn new(hub: Arc<LiveHub>, min_gap_ms: u64) -> Self {
        Self {
            hub,
            min_gap_ms,
            last_ms: None,
        }
    }

    /// Whether a snapshot offered at `now_ms` would be taken.
    pub fn due(&self, now_ms: u64) -> bool {
        self.last_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= self.min_gap_ms)
    }

    /// Publishes `s` when due (the hub itself ignores an unchanged reading).
    pub fn offer(&mut self, s: &StatsSnapshot, now_ms: u64) {
        if !self.due(now_ms) {
            return;
        }
        self.last_ms = Some(now_ms);
        self.hub
            .update_monitor(Some(MonitorReadings::from_stats(s)));
    }
}
