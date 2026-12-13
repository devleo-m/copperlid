//! Finite, plain-text system resource sampling for the CLI prototype.

use copperlid_core::metrics::{CapacityUsage, CpuTimes, MetricsCollector, MetricsSnapshot};
use std::{
    io::{self, Write},
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(1);

fn format_percent(value: Option<f64>) -> String {
    value.map_or_else(|| "Unavailable".into(), |value| format!("{value:.2}%"))
}

fn write_cpu(
    out: &mut impl Write,
    previous: Option<&CpuTimes>,
    current: Option<&CpuTimes>,
) -> io::Result<()> {
    let Some(current) = current else {
        return writeln!(out, "CPU total: Unavailable (source missing or invalid)");
    };
    let total = previous.map_or_else(
        || "Warming up".into(),
        |old| format_percent(current.total_utilization_since(old)),
    );
    writeln!(out, "CPU total: {total}")?;
    for id in current.logical.keys() {
        let usage = match previous {
            Some(old) if old.logical.contains_key(id) => {
                format_percent(current.logical_utilization_since(old, *id))
            }
            _ => "Warming up".into(),
        };
        writeln!(out, "CPU {id}: {usage}")?;
    }
    Ok(())
}

fn write_capacity(
    out: &mut impl Write,
    name: &str,
    total: Option<u64>,
    available: Option<u64>,
) -> io::Result<()> {
    let usage = CapacityUsage::from_total_available(total, available);
    writeln!(out, "{name} total: {}", super::format_bytes(total))?;
    writeln!(out, "{name} available: {}", super::format_bytes(available))?;
    writeln!(
        out,
        "{name} used: {}",
        super::format_bytes(usage.used_bytes)
    )?;
    writeln!(out, "{name} utilization: {}", format_percent(usage.percent))
}

fn write_sample(
    out: &mut impl Write,
    index: usize,
    count: usize,
    elapsed: Duration,
    previous: &MetricsSnapshot,
    current: &MetricsSnapshot,
) -> io::Result<()> {
    writeln!(
        out,
        "\nSAMPLE {index}/{count} ({:.3} s)",
        elapsed.as_secs_f64()
    )?;
    if elapsed.is_zero() {
        writeln!(out, "CPU total: Unavailable (invalid interval)")?;
    } else {
        write_cpu(out, previous.cpu.as_ref(), current.cpu.as_ref())?;
    }
    if let Some(memory) = current.memory {
        write_capacity(out, "RAM", memory.total_bytes, memory.available_bytes)?;
        write_capacity(out, "Swap", memory.swap_total_bytes, memory.swap_free_bytes)?;
    } else {
        writeln!(out, "RAM and swap: Unavailable (source missing or invalid)")?;
    }
    super::io_view::write_rates(out, previous, current, elapsed)
}

/// Collect a baseline, then exactly `count` intervals, without retaining history.
pub(super) fn run(
    collector: &impl MetricsCollector,
    count: usize,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut previous_at = Instant::now();
    let mut previous = collector.collect_metrics()?;
    writeln!(out, "Copperlid — System resource sampling")?;
    writeln!(
        out,
        "Read-only | Local | Offline | {count} interval(s), nominally 1 s each"
    )?;
    writeln!(
        out,
        "CPU: non-idle time, excluding iowait and including steal."
    )?;
    out.flush()?;
    for index in 1..=count {
        thread::sleep(INTERVAL);
        let current_at = Instant::now();
        let current = collector.collect_metrics()?;
        let elapsed = current_at.saturating_duration_since(previous_at);
        write_sample(out, index, count, elapsed, &previous, &current)?;
        out.flush()?;
        // Never bridge a failed observation or reuse an old baseline.
        previous = current;
        previous_at = current_at;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::{MemoryInfo, metrics::CpuCounters};
    use std::collections::BTreeMap;

    fn snapshot(counters: CpuCounters) -> MetricsSnapshot {
        MetricsSnapshot {
            cpu: Some(CpuTimes {
                total: counters,
                logical: BTreeMap::from([(2, counters)]),
            }),
            memory: Some(MemoryInfo {
                total_bytes: Some(100),
                available_bytes: Some(25),
                swap_total_bytes: Some(0),
                swap_free_bytes: Some(0),
            }),
            ..MetricsSnapshot::default()
        }
    }

    #[test]
    fn renders_cpu_memory_and_zero_swap() {
        let old = snapshot(CpuCounters([0; 8]));
        let new = snapshot(CpuCounters([50, 0, 0, 50, 0, 0, 0, 0]));
        let mut out = Vec::new();
        write_sample(&mut out, 1, 1, Duration::from_secs(1), &old, &new).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("SAMPLE 1/1 (1.000 s)"));
        assert!(text.contains("CPU total: 50.00%"));
        assert!(text.contains("CPU 2: 50.00%"));
        assert!(text.contains("RAM utilization: 75.00%"));
        assert!(text.contains("Swap used: 0.00 GiB (0 bytes)"));
        assert!(text.contains("Swap utilization: Unavailable"));
    }

    #[test]
    fn distinguishes_missing_baseline_from_missing_source() {
        let absent = MetricsSnapshot::default();
        let valid = snapshot(CpuCounters([10; 8]));
        let mut out = Vec::new();
        write_sample(&mut out, 1, 2, Duration::from_secs(1), &absent, &valid).unwrap();
        write_sample(&mut out, 2, 2, Duration::from_secs(1), &valid, &absent).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("CPU total: Warming up"));
        assert!(text.contains("CPU 2: Warming up"));
        assert!(text.contains("CPU total: Unavailable"));
        assert!(text.contains("RAM and swap: Unavailable"));
    }

    #[test]
    fn rejects_zero_elapsed_interval() {
        let old = snapshot(CpuCounters([0; 8]));
        let new = snapshot(CpuCounters([10; 8]));
        let mut out = Vec::new();
        write_sample(&mut out, 1, 1, Duration::ZERO, &old, &new).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("CPU total: Unavailable (invalid interval)"));
        assert!(text.contains("RAM utilization: 75.00%"));
    }
}
