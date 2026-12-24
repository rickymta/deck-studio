//! The heaviest processes on this machine, for the Top processes widget.

use std::collections::HashMap;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

const MB: u64 = 1_048_576;

/// One process, or (out of [`rank`]) every process of one name added up.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcSample {
    pub name: String,
    /// Out of a [`ProcessSource`] 100 means one core; out of [`rank`] the whole machine.
    pub cpu_pct: f32,
    pub mem_mb: u64,
}

/// A source of process readings, one entry per process.
pub trait ProcessSource: Send {
    fn sample(&mut self) -> Vec<ProcSample>;
}

/// Real-machine process source. CPU is measured between two calls, so the first call
/// reports 0 for every process.
pub struct SystemProcesses {
    sys: System,
}

impl Default for SystemProcesses {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProcesses {
    pub fn new() -> Self {
        Self { sys: System::new() }
    }
}

impl ProcessSource for SystemProcesses {
    fn sample(&mut self) -> Vec<ProcSample> {
        // Without tasks: on Linux a thread would otherwise count as one more process
        // and add the whole process's memory to its name again.
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .without_tasks(),
        );
        self.sys
            .processes()
            .values()
            .map(|p| ProcSample {
                name: p.name().to_string_lossy().into_owned(),
                cpu_pct: p.cpu_usage(),
                mem_mb: p.memory() / MB,
            })
            .collect()
    }
}

/// Sums samples that share a name, then returns the top `n` by CPU and the top `n` by memory.
/// `cpu_pct` is divided by `cores` so 100 means the whole machine; ties break by name.
pub fn rank(
    samples: Vec<ProcSample>,
    cores: usize,
    n: usize,
) -> (Vec<ProcSample>, Vec<ProcSample>) {
    let mut by_name: HashMap<String, (f32, u64)> = HashMap::new();
    for s in samples {
        let sum = by_name.entry(s.name).or_default();
        sum.0 += s.cpu_pct;
        sum.1 = sum.1.saturating_add(s.mem_mb);
    }
    let cores = cores.max(1) as f32;
    let mut by_cpu: Vec<ProcSample> = by_name
        .into_iter()
        .map(|(name, (cpu, mem_mb))| ProcSample {
            name,
            cpu_pct: cpu / cores,
            mem_mb,
        })
        .collect();
    let mut by_mem = by_cpu.clone();
    by_cpu.sort_by(|a, b| {
        b.cpu_pct
            .total_cmp(&a.cpu_pct)
            .then_with(|| a.name.cmp(&b.name))
    });
    by_mem.sort_by(|a, b| b.mem_mb.cmp(&a.mem_mb).then_with(|| a.name.cmp(&b.name)));
    by_cpu.truncate(n);
    by_mem.truncate(n);
    (by_cpu, by_mem)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, cpu_pct: f32, mem_mb: u64) -> ProcSample {
        ProcSample {
            name: name.into(),
            cpu_pct,
            mem_mb,
        }
    }

    #[test]
    fn rank_merges_same_name_and_orders_both_lists() {
        let samples = vec![
            p("chrome", 40.0, 300),
            p("chrome", 20.0, 200),
            p("code", 30.0, 900),
            p("idle", 0.0, 1),
        ];
        let (by_cpu, by_mem) = rank(samples, 4, 2);
        assert_eq!(by_cpu, vec![p("chrome", 15.0, 500), p("code", 7.5, 900)]);
        assert_eq!(by_mem, vec![p("code", 7.5, 900), p("chrome", 15.0, 500)]);
    }

    #[test]
    fn rank_breaks_ties_by_name() {
        let samples = vec![p("b", 10.0, 50), p("c", 10.0, 50), p("a", 10.0, 50)];
        let (by_cpu, by_mem) = rank(samples, 1, 2);
        let names = |v: &[ProcSample]| v.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&by_cpu), ["a", "b"]);
        assert_eq!(names(&by_mem), ["a", "b"]);
    }

    #[test]
    fn rank_handles_zero_cores_and_empty_input() {
        assert_eq!(rank(vec![], 0, 10), (vec![], vec![]));
        let (by_cpu, by_mem) = rank(vec![p("a", 50.0, 1)], 0, 10);
        assert_eq!(by_cpu, vec![p("a", 50.0, 1)]);
        assert_eq!(by_mem, by_cpu);
    }

    #[test]
    fn system_processes_report_this_process_and_its_cpu() {
        let exe = std::env::current_exe().unwrap();
        let exe = exe.file_name().unwrap().to_string_lossy().into_owned();
        // Linux cuts process names to 15 bytes.
        let is_me = |s: &ProcSample| !s.name.is_empty() && exe.starts_with(&s.name);

        let burn_cpu = || {
            let start = std::time::Instant::now();
            while start.elapsed() < sysinfo::MINIMUM_CPU_UPDATE_INTERVAL * 2 {
                std::hint::spin_loop();
            }
        };

        let mut source = SystemProcesses::new();
        source.sample();
        // Busy here too: on Linux sysinfo reports 0 for a process that had used no whole clock
        // tick (10 ms) of CPU at the previous sample.
        burn_cpu();
        source.sample();
        burn_cpu();
        let third = source.sample();

        let me = third.iter().find(|s| is_me(s)).expect("own process listed");
        assert!(me.mem_mb > 0, "{me:?}");
        assert!(me.cpu_pct > 0.0, "{me:?}");
    }
}
