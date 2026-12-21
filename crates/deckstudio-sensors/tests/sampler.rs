use deckstudio_sensors::{
    CpuStats, DiskStats, HISTORY_LEN, History, NetStats, RamStats, SensorSource, StatsSnapshot,
    SystemSource, net_rate, pick_disks,
};

struct Fake;
impl SensorSource for Fake {
    fn sample(&mut self, now_ms: u64) -> StatsSnapshot {
        StatsSnapshot {
            t: now_ms,
            cpu: CpuStats {
                name: "Fake CPU".into(),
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
}

#[test]
fn snapshot_with_missing_sensors_serializes_nulls() {
    let s = Fake.sample(5);
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"gpu\":null"), "{json}");
    assert!(json.contains("\"tempC\":null"), "{json}");
    assert!(json.contains("\"disks\":[]"), "{json}");
}

#[test]
fn history_is_capped_at_720() {
    let mut h = History::new();
    for t in 0..800 {
        h.push(deckstudio_sensors::StatsPoint::from_snapshot(
            &Fake.sample(t),
        ));
    }
    let p = h.points();
    assert_eq!(p.len(), HISTORY_LEN);
    assert_eq!(p[0].t, 80);
    assert_eq!(p[719].t, 799);
}

const GB: u64 = 1_000_000_000;

fn d(
    name: &str,
    total_gb: u64,
    avail_gb: u64,
    removable: bool,
    virt: bool,
) -> (String, u64, u64, bool, bool) {
    (
        name.to_string(),
        total_gb * GB,
        avail_gb * GB,
        removable,
        virt,
    )
}

#[test]
fn pick_disks_filters_and_caps() {
    let all = vec![
        d("small", 0, 0, false, false),
        d("usb", 500, 100, true, false),
        d("nas", 4000, 1000, false, true),
        d("a", 256, 56, false, false),
        d("b", 1000, 400, false, false),
        d("c", 512, 12, false, false),
        d("d", 2000, 1000, false, false),
        d("e", 128, 28, false, false),
    ];
    let got = pick_disks(&all);
    let names: Vec<_> = got.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["d", "b", "c", "a"]);
    assert_eq!(
        got[0],
        DiskStats {
            name: "d".into(),
            used_gb: 1000,
            total_gb: 2000
        }
    );
    assert_eq!(got[2].used_gb, 500);
}

#[test]
fn pick_disks_rounds_and_drops_under_1gb() {
    let all = vec![
        ("tiny".to_string(), GB - 1, 0, false, false),
        ("x".to_string(), 10 * GB + GB / 2, GB, false, false),
    ];
    let got = pick_disks(&all);
    assert_eq!(got.len(), 1);
    // total 10.5 GB -> 11 (rounded), used 9.5 GB -> 10 (rounded)
    assert_eq!(got[0].total_gb, 11);
    assert_eq!(got[0].used_gb, 10);
}

#[test]
fn net_rate_handles_reset() {
    assert_eq!(net_rate(1000, 500, 1000), 0);
    assert_eq!(net_rate(0, 1_000_000, 1000), 1_000_000);
    assert_eq!(net_rate(0, 1_000_000, 0), 0);
}

#[test]
#[ignore = "reads the real machine; run with --ignored"]
fn real_system_sample_has_ram() {
    let mut src = SystemSource::new();
    let _ = src.sample(0);
    std::thread::sleep(std::time::Duration::from_millis(1200));
    let s = src.sample(1200);
    println!("{}", serde_json::to_string(&s).unwrap());
    assert!(s.ram.total_mb > 0);
}
