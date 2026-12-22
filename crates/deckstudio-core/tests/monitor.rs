use std::sync::Arc;

use deckstudio_core::deck::Metric;
use deckstudio_core::live::LiveHub;
use deckstudio_core::monitor::{MonitorFeed, MonitorReadings, monitor_label};
use deckstudio_core::protocol::{CpuStats, GpuStats, NetStats, RamStats, StatsSnapshot};

fn stats(cpu: f32, ram_used: u64, gpu: Option<f32>, down: u64, up: u64) -> StatsSnapshot {
    StatsSnapshot {
        t: 0,
        cpu: CpuStats {
            name: "cpu".into(),
            load_pct: Some(cpu),
            clock_mhz: None,
            temp_c: None,
            power_w: None,
            voltage_v: None,
            core_load_pct: Vec::new(),
        },
        gpu: gpu.map(|g| GpuStats {
            name: "gpu".into(),
            load_pct: Some(g),
            temp_c: None,
            hotspot_c: None,
            power_w: None,
            vram_used_mb: None,
            vram_total_mb: None,
            clock_mhz: None,
        }),
        ram: RamStats {
            used_mb: ram_used,
            total_mb: 1000,
        },
        disks: Vec::new(),
        net: NetStats {
            down_bps: down,
            up_bps: up,
        },
    }
}

fn label(m: Metric, s: &StatsSnapshot) -> String {
    monitor_label(m, &MonitorReadings::from_stats(s))
}

#[test]
fn monitor_labels() {
    let s = stats(36.6, 620, Some(12.2), 262_500, 37_500);
    assert_eq!(label(Metric::Cpu, &s), "CPU 37%");
    assert_eq!(label(Metric::Ram, &s), "RAM 62%");
    assert_eq!(label(Metric::Gpu, &s), "GPU 12%");
    // bytes/s -> megabits/s, one decimal.
    assert_eq!(label(Metric::Net, &s), "↓2.1 ↑0.3 Mbps");
    // No GPU (or no NVML): a dash, never a panic.
    let none = stats(0.0, 0, None, 0, 0);
    assert_eq!(label(Metric::Gpu, &none), "GPU —");
    assert_eq!(label(Metric::Net, &none), "↓0.0 ↑0.0 Mbps");
    // No CPU reading.
    let mut no_cpu = none.clone();
    no_cpu.cpu.load_pct = None;
    assert_eq!(label(Metric::Cpu, &no_cpu), "CPU —");
}

#[test]
fn readings_are_rounded_so_equal_labels_are_equal_readings() {
    let a = MonitorReadings::from_stats(&stats(36.6, 620, None, 262_500, 37_500));
    let b = MonitorReadings::from_stats(&stats(37.4, 620, None, 262_700, 37_900));
    assert_eq!(a, b);
}

#[test]
fn monitor_state_rate_limited() {
    let hub = Arc::new(LiveHub::new());
    let mut rx = hub.subscribe();
    let mut feed = MonitorFeed::new(hub.clone(), 2_000);
    // Offers every 100 ms with a different value each time: one publish per 2 s.
    let mut changes = 0;
    for i in 0..45u64 {
        feed.offer(&stats(i as f32, 100, None, 0, 0), i * 100);
        if rx.has_changed().unwrap() {
            rx.borrow_and_update();
            changes += 1;
        }
    }
    // t = 0 (first), 2000, 4000 within 4.4 s.
    assert_eq!(changes, 3);
    assert!(hub.snapshot().monitor.is_some());
}
