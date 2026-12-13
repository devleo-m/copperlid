//! Linux CPU and memory sampling without walking the hardware inventory.

use copperlid_core::metrics::{CpuCounters, CpuTimes};
use std::collections::BTreeMap;

/// Parse the eight non-overlapping CPU counters. Guest/guest_nice are already
/// accounted for in user/nice; summing them again would inflate the total.
fn parse_counters<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<CpuCounters> {
    let mut values = [0; 8];
    for value in &mut values {
        *value = fields.next()?.parse().ok()?;
    }
    Some(CpuCounters(values))
}

fn parse_stat(input: &str) -> Option<CpuTimes> {
    let mut total = None;
    let mut logical = BTreeMap::new();
    for line in input.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        if name == "cpu" {
            if total.replace(parse_counters(fields)?).is_some() {
                return None;
            }
        } else if let Some(id) = name.strip_prefix("cpu") {
            let id = id.parse::<u32>().ok()?;
            if logical.insert(id, parse_counters(fields)?).is_some() {
                return None;
            }
        }
    }
    if logical.is_empty() {
        return None;
    }
    Some(CpuTimes {
        total: total?,
        logical,
    })
}

#[cfg(target_os = "linux")]
pub(crate) fn collect() -> copperlid_core::metrics::MetricsSnapshot {
    use std::fs;

    let cpu = fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|text| parse_stat(&text));
    let memory = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| super::parse_meminfo(&text).ok());
    copperlid_core::metrics::MetricsSnapshot {
        cpu,
        memory,
        disks: super::io_metrics::read_disks(std::path::Path::new("/sys/block")),
        network: super::io_metrics::read_network(std::path::Path::new("/sys/class/net")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sparse_cpu_ids_without_double_counting_guest() {
        let parsed = parse_stat("cpu 10 20 30 40 50 60 70 80 90 100\ncpu2 1 2 3 4 5 6 7 8 9 10\ncpu7 0 0 0 0 0 0 0 0\nintr 4\nbtime 123\n").unwrap();
        assert_eq!(parsed.total, CpuCounters([10, 20, 30, 40, 50, 60, 70, 80]));
        assert_eq!(
            parsed.logical.keys().copied().collect::<Vec<_>>(),
            vec![2, 7]
        );
        assert_eq!(parsed.logical[&2], CpuCounters([1, 2, 3, 4, 5, 6, 7, 8]));
    }

    #[test]
    fn rejects_truncated_malformed_and_duplicate_rows() {
        let valid = "cpu 1 2 3 4 5 6 7 8\ncpu0 1 2 3 4 5 6 7 8\n";
        for row in [
            "cpu0 1 2 3 4 5 6 7 8",
            "cpu 1 2 3 4 5 6 7 8",
            "cpu1 1 2 3 4",
            "cpu1 1 2 3 4 5 6 7 x",
            "cpuX 1 2 3 4 5 6 7 8",
            "cpu1 18446744073709551616 2 3 4 5 6 7 8",
        ] {
            assert!(parse_stat(&format!("{valid}{row}\n")).is_none());
        }
    }

    #[test]
    fn requires_aggregate_and_logical_rows() {
        assert!(parse_stat("cpu 1 2 3 4 5 6 7 8\n").is_none());
        assert!(parse_stat("cpu0 1 2 3 4 5 6 7 8\n").is_none());
        assert!(parse_stat("").is_none());
    }
}
