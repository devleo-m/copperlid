//! Versioned, minimized JSON Lines for explicitly requested local output.

use copperlid_core::metrics::CapacityUsage;
use copperlid_engine::Frame;
use serde_json::{Value, json};
use std::io::{self, Write};

fn capacity(total: Option<u64>, available: Option<u64>) -> Value {
    let usage = CapacityUsage::from_total_available(total, available);
    json!({ "total_bytes": total, "available_bytes": available, "used_bytes": usage.used_bytes, "utilization_percent": usage.percent })
}

/// No process names, UID, command lines, mount paths, addresses or raw OS errors.
/// Interface/device names and process IDs remain local identifiers: review before sharing.
pub fn frame_value(frame: &Frame) -> Value {
    let old = &frame.previous.metrics;
    let current = &frame.current.metrics;
    let elapsed = frame.elapsed;
    let cpu = current.cpu.as_ref().map(|cpu| {
        let logical: Vec<_> = cpu
            .logical
            .keys()
            .map(|id| {
                let percent = if elapsed.is_zero() {
                    None
                } else {
                    old.cpu
                        .as_ref()
                        .and_then(|prev| cpu.logical_utilization_since(prev, *id))
                };
                json!({ "id": id, "utilization_percent": percent })
            })
            .collect();
        json!({ "utilization_percent": frame.cpu_percent(), "logical": logical })
    });
    let ram = current
        .memory
        .map(|m| capacity(m.total_bytes, m.available_bytes));
    let swap = current
        .memory
        .map(|m| capacity(m.swap_total_bytes, m.swap_free_bytes));
    let disks = current.disks.as_ref().map(|disks| disks.iter().map(|(name, disk)| {
        let rates = old.disks.as_ref().and_then(|old| old.get(name)).and_then(|old| disk.rates_since(*old, elapsed));
        json!({ "name": crate::safe_text(Some(name)), "read_bytes_per_sec": rates.map(|r| r.read_bytes_per_sec), "write_bytes_per_sec": rates.map(|r| r.write_bytes_per_sec), "read_ops_per_sec": rates.map(|r| r.read_ops_per_sec), "write_ops_per_sec": rates.map(|r| r.write_ops_per_sec) })
    }).collect::<Vec<_>>());
    let network = current.network.as_ref().map(|network| network.iter().map(|(name, interface)| {
        let rates = old.network.as_ref().and_then(|old| old.get(name)).and_then(|old| interface.rates_since(old, elapsed));
        json!({ "name": crate::safe_text(Some(name)), "ifindex": interface.ifindex, "state": interface.state.as_deref().map(|s| crate::safe_text(Some(s))), "rx_bytes": interface.rx_bytes, "tx_bytes": interface.tx_bytes, "rx_bytes_per_sec": rates.map(|r| r.rx_bytes_per_sec), "tx_bytes_per_sec": rates.map(|r| r.tx_bytes_per_sec) })
    }).collect::<Vec<_>>());
    let processes = frame.current.processes.as_ref().map(|snapshot| {
        let rows: Vec<_> = snapshot.processes.values().map(|p| {
            let cpu = frame.previous.processes.as_ref().and_then(|old| crate::process_view::cpu_usage(p, old, snapshot));
            json!({ "pid": p.identity.pid, "parent_pid": p.parent_pid, "start_ticks": p.identity.start_ticks, "state": p.state, "cpu_percent": cpu, "resident_bytes": p.resident_bytes, "age_seconds": p.age_seconds })
        }).collect();
        json!({ "visible": snapshot.processes.len(), "skipped": snapshot.skipped, "rows": rows })
    });
    json!({
        "schema_version": 1,
        "sequence": frame.sequence,
        "elapsed_seconds": elapsed.as_secs_f64(),
        "since_start_seconds": frame.since_start.as_secs_f64(),
        "metrics_error": frame.current.metrics_error.map(|kind| format!("{kind:?}")),
        "cpu": cpu, "ram": ram, "swap": swap, "disks": disks, "network": network,
        "processes_requested": frame.processes_requested,
        "processes_error": frame.current.processes_error.map(|kind| format!("{kind:?}")),
        "processes": processes
    })
}

pub fn write_json_line(out: &mut impl Write, frame: &Frame) -> io::Result<()> {
    serde_json::to_writer(&mut *out, &frame_value(frame)).map_err(io::Error::other)?;
    writeln!(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::{
        MemoryInfo,
        metrics::MetricsSnapshot,
        processes::{ProcessIdentity, ProcessInfo, ProcessSnapshot},
    };
    use copperlid_engine::Observation;
    use std::{
        collections::BTreeMap,
        sync::Arc,
        time::{Duration, Instant},
    };

    #[test]
    fn json_is_versioned_minimized_and_preserves_zero_and_null() {
        let at = Instant::now();
        let previous = Arc::new(Observation {
            at,
            metrics: MetricsSnapshot::default(),
            metrics_error: None,
            processes: None,
            processes_error: None,
        });
        let p = ProcessInfo {
            identity: ProcessIdentity {
                pid: 1,
                start_ticks: 1,
            },
            parent_pid: 0,
            name: "PRIVATE_NAME".into(),
            state: 'S',
            real_uid: Some(1234),
            resident_bytes: Some(0),
            age_seconds: Some(1.0),
            cpu_ticks: 0,
            observed_at: at,
        };
        let current = Arc::new(Observation {
            at,
            metrics: MetricsSnapshot {
                memory: Some(MemoryInfo {
                    total_bytes: Some(100),
                    available_bytes: Some(100),
                    ..MemoryInfo::default()
                }),
                ..MetricsSnapshot::default()
            },
            metrics_error: None,
            processes: Some(ProcessSnapshot {
                processes: BTreeMap::from([(1, p)]),
                ticks_per_second: 100,
                skipped: 0,
            }),
            processes_error: None,
        });
        let frame = Frame {
            sequence: 1,
            elapsed: Duration::from_secs(1),
            since_start: Duration::from_secs(1),
            previous,
            current,
            processes_requested: true,
        };
        let mut out = Vec::new();
        write_json_line(&mut out, &frame).unwrap();
        assert_eq!(out.iter().filter(|&&b| b == b'\n').count(), 1);
        let value: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["ram"]["used_bytes"], 0);
        assert!(value["cpu"].is_null());
        assert!(value["processes"]["rows"][0]["cpu_percent"].is_null());
        assert!(value["processes"]["rows"][0].get("real_uid").is_none());
        assert!(!String::from_utf8(out).unwrap().contains("PRIVATE_NAME"));
    }
}
