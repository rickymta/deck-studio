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

/// The build number of Windows (22000 and up is Windows 11); `None` on other systems.
pub fn windows_build() -> Option<u32> {
    if !cfg!(windows) {
        return None;
    }
    sysinfo::System::kernel_version()?.trim().parse().ok()
}

/// A source of stats snapshots. `now_ms` is stamped into `StatsSnapshot::t`.
pub trait SensorSource: Send {
    fn sample(&mut self, now_ms: u64) -> StatsSnapshot;
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_build_number_is_known_on_windows_only() {
        let build = super::windows_build();
        assert_eq!(build.is_some(), cfg!(windows));
        // Windows 10 and Server 2016 start at 10240.
        assert!(build.is_none_or(|b| b >= 10240), "{build:?}");
    }
}
