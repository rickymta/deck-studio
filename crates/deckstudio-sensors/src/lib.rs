//! Reads CPU / GPU / RAM / disk / network stats on the agent machine into the
//! protocol's [`StatsSnapshot`]. Anything that cannot be read becomes `None`
//! (or an empty list) — sensors never panic and never fail the sample.

mod nvml;
mod processes;
mod sysinfo_source;

pub use deckstudio_core::history::{HISTORY_INTERVAL_MS, HISTORY_LEN, History};
pub use deckstudio_core::protocol::{
    CpuStats, DiskStats, GpuStats, NetStats, RamStats, StatsPoint, StatsSnapshot,
};
pub use nvml::NvmlGpu;
pub use processes::{ProcSample, ProcessSource, SystemProcesses, rank};
pub use sysinfo_source::{SystemSource, net_rate, pick_disks};

/// A source of stats snapshots. `now_ms` is stamped into `StatsSnapshot::t`.
pub trait SensorSource: Send {
    fn sample(&mut self, now_ms: u64) -> StatsSnapshot;
}
