//! Versioned, explicitly requested summary exports. No machine identifiers or free text.

use copperlid_core::metrics::CapacityUsage;
use copperlid_engine::Frame;
use serde_json::{Map, Value, json};
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Csv,
}

impl Format {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "json" => Some(Self::Json),
            "csv" => Some(Self::Csv),
            _ => None,
        }
    }
}

pub const COLUMNS: [&str; 20] = [
    "schema_version",
    "sequence",
    "elapsed_seconds",
    "since_start_seconds",
    "cpu_percent",
    "logical_cpu_count",
    "ram_total_bytes",
    "ram_available_bytes",
    "ram_used_bytes",
    "ram_percent",
    "swap_total_bytes",
    "swap_free_bytes",
    "swap_used_bytes",
    "swap_percent",
    "disk_count",
    "network_interface_count",
    "process_count",
    "process_skipped",
    "metrics_error",
    "processes_error",
];

/// Strict allowlist: only numeric values, booleans and null. Never serialize raw snapshots.
fn values(frame: &Frame) -> [Value; COLUMNS.len()] {
    let m = &frame.current.metrics;
    let memory = m.memory.unwrap_or_default();
    let ram = CapacityUsage::from_total_available(memory.total_bytes, memory.available_bytes);
    let swap = CapacityUsage::from_total_available(memory.swap_total_bytes, memory.swap_free_bytes);
    [
        json!(1),
        json!(frame.sequence),
        json!(frame.elapsed.as_secs_f64()),
        json!(frame.since_start.as_secs_f64()),
        json!(frame.cpu_percent()),
        json!(m.cpu.as_ref().map(|cpu| cpu.logical.len())),
        json!(memory.total_bytes),
        json!(memory.available_bytes),
        json!(ram.used_bytes),
        json!(ram.percent),
        json!(memory.swap_total_bytes),
        json!(memory.swap_free_bytes),
        json!(swap.used_bytes),
        json!(swap.percent),
        json!(m.disks.as_ref().map(|disks| disks.len())),
        json!(m.network.as_ref().map(|network| network.len())),
        json!(frame.current.processes.as_ref().map(|p| p.processes.len())),
        json!(frame.current.processes.as_ref().map(|p| p.skipped)),
        json!(frame.current.metrics_error.is_some()),
        json!(
            frame
                .processes_requested
                .then_some(frame.current.processes_error.is_some())
        ),
    ]
}

pub fn write_header(out: &mut impl Write, format: Format) -> io::Result<()> {
    if format == Format::Csv {
        writeln!(out, "{}", COLUMNS.join(","))?;
    }
    Ok(())
}

pub fn write_record(out: &mut impl Write, format: Format, frame: &Frame) -> io::Result<()> {
    let values = values(frame);
    match format {
        Format::Json => {
            let object: Map<String, Value> =
                COLUMNS.into_iter().map(str::to_owned).zip(values).collect();
            serde_json::to_writer(&mut *out, &object).map_err(io::Error::other)?;
            writeln!(out)
        }
        Format::Csv => {
            // No untrusted strings enter CSV cells: numeric values and booleans only.
            for (index, value) in values.iter().enumerate() {
                if index != 0 {
                    write!(out, ",")?;
                }
                match value {
                    Value::Null => {}
                    Value::Number(_) | Value::Bool(_) => write!(out, "{value}")?,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "unexpected summary field type",
                        ));
                    }
                }
            }
            writeln!(out)
        }
    }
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

    fn fixture() -> Frame {
        let at = Instant::now();
        let p = ProcessInfo {
            identity: ProcessIdentity {
                pid: 55555,
                start_ticks: 77,
            },
            parent_pid: 1,
            name: "=PRIVATE_NAME".into(),
            state: 'S',
            real_uid: Some(12345),
            resident_bytes: Some(0),
            age_seconds: None,
            cpu_ticks: 0,
            observed_at: at,
        };
        let previous = Arc::new(Observation {
            at,
            metrics: MetricsSnapshot::default(),
            metrics_error: None,
            processes: None,
            processes_error: None,
        });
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
                processes: BTreeMap::from([(55555, p)]),
                ticks_per_second: 100,
                skipped: 0,
            }),
            processes_error: None,
        });
        Frame {
            sequence: 1,
            elapsed: Duration::from_secs(1),
            since_start: Duration::from_secs(1),
            previous,
            current,
            processes_requested: true,
        }
    }

    #[test]
    fn json_has_only_allowlisted_fields_and_preserves_zero() {
        let mut out = Vec::new();
        write_record(&mut out, Format::Json, &fixture()).unwrap();
        let text = String::from_utf8(out).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), COLUMNS.len());
        assert!(COLUMNS.iter().all(|key| object.contains_key(*key)));
        assert!(
            object
                .values()
                .all(|v| v.is_number() || v.is_boolean() || v.is_null())
        );
        assert_eq!(value["ram_used_bytes"], 0);
        assert_eq!(value["process_count"], 1);
        assert!(value["cpu_percent"].is_null());
        assert!(!text.contains("PRIVATE_NAME"));
        assert!(!text.contains("55555"));
        assert!(!text.contains("12345"));
    }

    #[test]
    fn csv_has_stable_columns_and_empty_unknown_cells() {
        let mut out = Vec::new();
        write_header(&mut out, Format::Csv).unwrap();
        write_record(&mut out, Format::Csv, &fixture()).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], COLUMNS.join(","));
        let cells: Vec<_> = lines[1].split(',').collect();
        assert_eq!(cells.len(), COLUMNS.len());
        assert_eq!(cells[4], "");
        assert_eq!(cells[8], "0");
        assert_eq!(cells[16], "1");
        assert!(
            cells.iter().all(|v| v.is_empty()
                || v.parse::<f64>().is_ok()
                || matches!(*v, "true" | "false"))
        );
    }

    #[test]
    fn write_errors_are_propagated() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        assert!(write_header(&mut Broken, Format::Csv).is_err());
        assert!(write_record(&mut Broken, Format::Json, &fixture()).is_err());
        assert!(write_record(&mut Broken, Format::Csv, &fixture()).is_err());
    }
}
