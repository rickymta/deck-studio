//! `SystemSource`: CPU/RAM/disk/network/temperature via `sysinfo`, GPU via NVML.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use deckstudio_core::protocol::{CpuStats, DiskStats, NetStats, RamStats, StatsSnapshot};
use sysinfo::{Components, DiskRefreshKind, Disks, MINIMUM_CPU_UPDATE_INTERVAL, Networks, System};

use crate::SensorSource;
use crate::nvml::NvmlGpu;

const GB: u64 = 1_000_000_000;
const MB: u64 = 1_048_576;
const MAX_DISKS: usize = 4;
/// How often the mount list is re-read; in between only usage numbers refresh.
const DISK_RELIST_INTERVAL: Duration = Duration::from_secs(60);

/// Labels (lowercased substrings) of temperature sensors that belong to the CPU.
const CPU_TEMP_LABELS: [&str; 4] = ["cpu", "package", "tctl", "core"];

/// File systems that are network-backed or virtual, never real fixed disks.
const VIRTUAL_FS: [&str; 17] = [
    "nfs",
    "nfs4",
    "smbfs",
    "cifs",
    "smb",
    "afpfs",
    "autofs",
    "devfs",
    "tmpfs",
    "overlay",
    "squashfs",
    "fuse.sshfs",
    "fuse.rclone",
    "9p",
    "webdav",
    "ramfs",
    "procfs",
];

/// Mount point prefixes of virtual/auxiliary volumes. On macOS the user data
/// lives on the APFS container shared with `/`, and `/System/Volumes/*`
/// (Data, VM, Preboot, Update, ...) are firmlinked helper volumes that would
/// show the same container several times.
const VIRTUAL_MOUNT_PREFIXES: [&str; 8] = [
    "/System/Volumes/",
    "/private/var/vm",
    "/dev",
    "/proc",
    "/sys",
    "/run",
    "/snap",
    "/var/lib/docker",
];

/// `mount` is `prefix` itself or lies below it (separator-aware, so `/development`
/// does not match `/dev`).
fn mount_under(mount: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    mount == prefix
        || mount
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn is_virtual(fs: &str, mount: &str) -> bool {
    let fs = fs.to_ascii_lowercase();
    VIRTUAL_FS.contains(&fs.as_str())
        || VIRTUAL_MOUNT_PREFIXES.iter().any(|p| mount_under(mount, p))
}

/// Bytes per second from two cumulative byte counters. A counter reset or
/// wrap (`now < prev`) or zero elapsed time yields 0.
pub fn net_rate(prev_total: u64, now_total: u64, elapsed_ms: u64) -> u64 {
    if elapsed_ms == 0 || now_total < prev_total {
        return 0;
    }
    ((now_total - prev_total) as u128 * 1000 / elapsed_ms as u128) as u64
}

/// Picks up to 4 fixed disks: drops removable, network/virtual and < 1 GB
/// entries, sorts by total size descending. Input tuple is
/// `(name, total bytes, available bytes, removable, network_or_virtual)`.
/// GB values are rounded to the nearest whole GB (decimal, 1e9).
pub fn pick_disks(all: &[(String, u64, u64, bool, bool)]) -> Vec<DiskStats> {
    let mut v: Vec<_> = all
        .iter()
        .filter(|(_, total, _, removable, virt)| !removable && !virt && *total >= GB)
        .collect();
    v.sort_by_key(|d| std::cmp::Reverse(d.1));
    v.into_iter()
        .take(MAX_DISKS)
        .map(|(name, total, avail, _, _)| DiskStats {
            name: name.clone(),
            used_gb: round_gb(total.saturating_sub(*avail)),
            total_gb: round_gb(*total),
        })
        .collect()
}

fn round_gb(bytes: u64) -> u64 {
    (bytes + GB / 2) / GB
}

/// Cumulative `(received, transmitted)` bytes per interface name.
type NetCounters = HashMap<String, (u64, u64)>;

/// Bytes `(down, up)` moved since `prev`, summed over interfaces present in both
/// samples. An interface that just appeared (its since-boot counter would look like a
/// huge one-sample burst) or whose counter went backwards contributes nothing.
pub(crate) fn net_delta(prev: &NetCounters, now: &NetCounters) -> (u64, u64) {
    now.iter()
        .filter_map(|(name, &(d, u))| {
            let &(pd, pu) = prev.get(name)?;
            Some((d.saturating_sub(pd), u.saturating_sub(pu)))
        })
        .fold((0u64, 0u64), |(a, b), (d, u)| {
            (a.saturating_add(d), b.saturating_add(u))
        })
}

struct NetState {
    nets: Networks,
    last: NetCounters,
    at: Instant,
}

/// Real-machine sensor source. Parts that are unavailable leave
/// the matching part of the snapshot empty rather than failing.
pub struct SystemSource {
    sys: Option<System>,
    disks: Option<Disks>,
    disks_listed_at: Instant,
    /// When the CPU counters were last refreshed (or the source was built).
    cpu_refreshed_at: Instant,
    components: Option<Components>,
    net: Option<NetState>,
    gpu: Option<NvmlGpu>,
}

impl Default for SystemSource {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemSource {
    pub fn new() -> Self {
        let mut sys = Some(System::new());
        if let Some(s) = sys.as_mut() {
            s.refresh_cpu_all();
            s.refresh_memory();
        }
        let net = Some(Networks::new_with_refreshed_list()).map(|nets| NetState {
            last: net_counters(&nets),
            nets,
            at: Instant::now(),
        });
        let now = Instant::now();
        Self {
            sys,
            disks: Some(Disks::new_with_refreshed_list_specifics(storage_only())),
            disks_listed_at: now,
            cpu_refreshed_at: now,
            components: Some(Components::new_with_refreshed_list()),
            net,
            gpu: NvmlGpu::new(),
        }
    }

    fn cpu_stats(&mut self) -> CpuStats {
        let temp_c = self.components.as_mut().and_then(|c| {
            c.refresh(false);
            c.iter()
                .filter(|comp| {
                    let l = comp.label().to_lowercase();
                    CPU_TEMP_LABELS.iter().any(|k| l.contains(k))
                })
                .filter_map(|comp| comp.temperature())
                .filter(|t| t.is_finite())
                .reduce(f32::max)
        });
        let Some(sys) = self.sys.as_mut() else {
            return CpuStats {
                name: String::new(),
                load_pct: None,
                clock_mhz: None,
                temp_c,
                power_w: None,
                voltage_v: None,
                core_load_pct: vec![],
            };
        };
        // sysinfo needs MINIMUM_CPU_UPDATE_INTERVAL between refreshes to compute a load;
        // before that, report "unknown" instead of a bogus 0 %.
        let load_ready = self.cpu_refreshed_at.elapsed() >= MINIMUM_CPU_UPDATE_INTERVAL;
        if load_ready {
            sys.refresh_cpu_all();
            self.cpu_refreshed_at = Instant::now();
        }
        let cpus = sys.cpus();
        let avg_freq = if cpus.is_empty() {
            0
        } else {
            cpus.iter().map(|c| c.frequency()).sum::<u64>() / cpus.len() as u64
        };
        CpuStats {
            name: cpus
                .first()
                .map(|c| c.brand().trim().to_string())
                .unwrap_or_default(),
            load_pct: (load_ready && !cpus.is_empty())
                .then(|| sys.global_cpu_usage())
                .and_then(finite),
            clock_mhz: (avg_freq > 0).then_some(avg_freq as u32),
            temp_c,
            power_w: None,
            voltage_v: None,
            core_load_pct: if load_ready {
                finite_loads(cpus.iter().map(|c| c.cpu_usage()))
            } else {
                vec![]
            },
        }
    }

    fn ram_stats(&mut self) -> RamStats {
        match self.sys.as_mut() {
            Some(sys) => {
                sys.refresh_memory();
                RamStats {
                    used_mb: sys.used_memory() / MB,
                    total_mb: sys.total_memory() / MB,
                }
            }
            None => RamStats {
                used_mb: 0,
                total_mb: 0,
            },
        }
    }

    fn disk_stats(&mut self) -> Vec<DiskStats> {
        let Some(disks) = self.disks.as_mut() else {
            return vec![];
        };
        if self.disks_listed_at.elapsed() >= DISK_RELIST_INTERVAL {
            disks.refresh_specifics(true, storage_only());
            self.disks_listed_at = Instant::now();
        } else {
            for d in disks.list_mut() {
                d.refresh_specifics(storage_only());
            }
        }
        let all: Vec<_> = disks
            .iter()
            .map(|d| {
                let mount = d.mount_point().to_string_lossy().into_owned();
                let label = d.name().to_string_lossy().into_owned();
                let name = if cfg!(windows) || label.is_empty() {
                    mount.clone()
                } else {
                    label
                };
                let virt = is_virtual(&d.file_system().to_string_lossy(), &mount);
                (
                    name,
                    d.total_space(),
                    d.available_space(),
                    d.is_removable(),
                    virt,
                )
            })
            .collect();
        pick_disks(&all)
    }

    fn net_stats(&mut self) -> NetStats {
        let Some(st) = self.net.as_mut() else {
            return NetStats {
                down_bps: 0,
                up_bps: 0,
            };
        };
        st.nets.refresh(true);
        let now = net_counters(&st.nets);
        let elapsed_ms = st.at.elapsed().as_millis() as u64;
        let (down, up) = net_delta(&st.last, &now);
        let out = NetStats {
            down_bps: net_rate(0, down, elapsed_ms),
            up_bps: net_rate(0, up, elapsed_ms),
        };
        st.last = now;
        st.at = Instant::now();
        out
    }
}

fn storage_only() -> DiskRefreshKind {
    DiskRefreshKind::nothing().with_storage()
}

/// Cumulative counters of non-loopback interfaces.
fn net_counters(nets: &Networks) -> NetCounters {
    nets.iter()
        .filter(|(name, _)| !is_loopback(name))
        .map(|(name, n)| (name.clone(), (n.total_received(), n.total_transmitted())))
        .collect()
}

fn is_loopback(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "lo" || n.starts_with("lo0") || n.contains("loopback")
}

impl SensorSource for SystemSource {
    fn sample(&mut self, now_ms: u64) -> StatsSnapshot {
        StatsSnapshot {
            t: now_ms,
            cpu: self.cpu_stats(),
            gpu: self.gpu.as_ref().and_then(|g| g.sample()),
            ram: self.ram_stats(),
            disks: self.disk_stats(),
            net: self.net_stats(),
        }
    }
}

/// `Some(v)` only for a finite value: NaN/inf would serialize as `null` and break the
/// phone's strict decoding of the whole stats frame.
fn finite(v: f32) -> Option<f32> {
    v.is_finite().then_some(v)
}

/// Per-core loads with non-finite readings replaced by 0.0, so the list keeps one entry
/// per core (indexes stay meaningful) and every element is a plain number.
fn finite_loads(loads: impl Iterator<Item = f32>) -> Vec<f32> {
    loads.map(|v| finite(v).unwrap_or(0.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_filters_respect_separators() {
        assert!(!is_virtual("NTFS", "C:\\"));
        assert!(!is_virtual("apfs", "/"));
        assert!(!is_virtual("ext4", "/development"));
        assert!(!is_virtual("ext4", "/devices-extra/data"));
        assert!(is_virtual("apfs", "/System/Volumes/Data"));
        assert!(is_virtual("tmpfs", "/mnt/x"));
        assert!(is_virtual("NFS", "/mnt/share"));
        assert!(is_virtual("ext4", "/dev"));
        assert!(is_virtual("ext4", "/dev/shm"));
        assert!(is_virtual("ext4", "/var/lib/docker/overlay2"));
    }

    #[test]
    fn loopback_detection() {
        assert!(is_loopback("lo0"));
        assert!(is_loopback("lo"));
        assert!(is_loopback("Loopback Pseudo-Interface 1"));
        assert!(!is_loopback("en0"));
        assert!(!is_loopback("eth0"));
        assert!(!is_loopback("wlo1"));
    }

    fn counters(items: &[(&str, u64, u64)]) -> NetCounters {
        items
            .iter()
            .map(|&(n, d, u)| (n.to_owned(), (d, u)))
            .collect()
    }

    #[test]
    fn new_interface_does_not_spike() {
        let prev = counters(&[("en0", 1_000, 500)]);
        let now = counters(&[("en0", 3_000, 900), ("utun3", 9_000_000_000, 7_000_000_000)]);
        assert_eq!(net_delta(&prev, &now), (2_000, 400));
    }

    #[test]
    fn vanished_interface_and_counter_reset_are_ignored() {
        let prev = counters(&[("en0", 5_000, 5_000), ("en1", 100, 100)]);
        let now = counters(&[("en0", 10, 6_000)]);
        assert_eq!(net_delta(&prev, &now), (0, 1_000));
    }

    #[test]
    fn first_cpu_sample_is_unknown_then_known() {
        let mut src = SystemSource::new();
        let first = src.sample(0);
        // On a slow machine (e.g. a CI runner) building the source can itself take longer
        // than MINIMUM_CPU_UPDATE_INTERVAL; then the first load is already valid. Either way it
        // is never a bogus value: unknown, or a real percentage.
        match first.cpu.load_pct {
            None => assert!(first.cpu.core_load_pct.is_empty()),
            Some(p) => assert!((0.0..=100.0).contains(&p), "load {p}"),
        }
        std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL + Duration::from_millis(50));
        let second = src.sample(1);
        assert!(second.cpu.load_pct.is_some());
        assert!(!second.cpu.core_load_pct.is_empty());
    }

    #[test]
    fn non_finite_readings_never_reach_the_wire() {
        assert_eq!(finite(f32::NAN), None);
        assert_eq!(finite(f32::INFINITY), None);
        assert_eq!(finite(12.5), Some(12.5));
        let loads = finite_loads([1.0, f32::NAN, f32::NEG_INFINITY, 3.0].into_iter());
        assert_eq!(loads, vec![1.0, 0.0, 0.0, 3.0]);
    }
}
