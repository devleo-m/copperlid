//! Plain-text presentation of storage and network metrics.

use copperlid_core::{io_metrics::VolumeInfo, metrics::MetricsSnapshot};
use std::{
    io::{self, Write},
    time::Duration,
};

pub(super) fn write_rates(
    out: &mut impl Write,
    previous: &MetricsSnapshot,
    current: &MetricsSnapshot,
    elapsed: Duration,
) -> io::Result<()> {
    writeln!(
        out,
        "DISK I/O (whole devices; do not sum overlapping devices)"
    )?;
    match &current.disks {
        None => writeln!(out, "Unavailable")?,
        Some(disks) if disks.is_empty() => writeln!(out, "No readable matching devices")?,
        Some(disks) => {
            for (name, disk) in disks {
                let rates = previous
                    .disks
                    .as_ref()
                    .and_then(|old| old.get(name))
                    .and_then(|old| disk.rates_since(*old, elapsed));
                let label = super::safe_text(Some(name));
                match rates {
                    Some(r) => writeln!(
                        out,
                        "{label}: read {:.2} B/s ({:.2} IOPS) | write {:.2} B/s ({:.2} IOPS)",
                        r.read_bytes_per_sec,
                        r.read_ops_per_sec,
                        r.write_bytes_per_sec,
                        r.write_ops_per_sec
                    )?,
                    None => writeln!(out, "{label}: rates unavailable (no valid interval)")?,
                }
            }
        }
    }
    writeln!(
        out,
        "NETWORK (interface counters; not internet-only traffic)"
    )?;
    match &current.network {
        None => writeln!(out, "Unavailable")?,
        Some(interfaces) if interfaces.is_empty() => writeln!(out, "No readable interfaces")?,
        Some(interfaces) => {
            for (name, interface) in interfaces {
                let rates = previous
                    .network
                    .as_ref()
                    .and_then(|old| old.get(name))
                    .and_then(|old| interface.rates_since(old, elapsed));
                let label = super::safe_text(Some(name));
                let state = super::safe_text(interface.state.as_deref());
                writeln!(
                    out,
                    "{label} (ifindex {}, {state}): RX {} bytes | TX {} bytes",
                    interface.ifindex, interface.rx_bytes, interface.tx_bytes
                )?;
                match rates {
                    Some(r) => writeln!(
                        out,
                        "  RX {:.2} B/s | TX {:.2} B/s",
                        r.rx_bytes_per_sec, r.tx_bytes_per_sec
                    )?,
                    None => writeln!(out, "  Rates unavailable (no valid interval)")?,
                }
            }
        }
    }
    Ok(())
}

pub(super) fn write_volumes(out: &mut impl Write, volumes: &[VolumeInfo]) -> io::Result<()> {
    writeln!(out, "Copperlid — Local filesystem capacity")?;
    writeln!(
        out,
        "Read-only | Local | Offline | Selected filesystem types only"
    )?;
    if volumes.is_empty() {
        writeln!(out, "No matching mount points")?;
    }
    for volume in volumes {
        writeln!(
            out,
            "\n{} ({})",
            super::safe_text(Some(&volume.mount_point)),
            super::safe_text(Some(&volume.filesystem))
        )?;
        if let Some(capacity) = volume.capacity {
            writeln!(
                out,
                "Total:     {}",
                super::format_bytes(Some(capacity.total_bytes))
            )?;
            writeln!(
                out,
                "Used:      {}",
                super::format_bytes(Some(capacity.used_bytes))
            )?;
            writeln!(
                out,
                "Available: {}",
                super::format_bytes(Some(capacity.available_bytes))
            )?;
            writeln!(
                out,
                "Free:      {}",
                super::format_bytes(Some(capacity.free_bytes))
            )?;
            let usage = capacity
                .utilization()
                .map_or_else(|| "Unavailable".into(), |v| format!("{v:.2}%"));
            writeln!(out, "Utilization: {usage}")?;
        } else {
            writeln!(out, "Capacity: Unavailable")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::io_metrics::{DiskCounters, FilesystemCapacity, NetworkCounters};
    use std::collections::BTreeMap;

    #[test]
    fn shows_rates_and_new_interfaces_without_guessing() {
        let disk = DiskCounters {
            sequence: Some(1),
            read_ops: 0,
            write_ops: 0,
            read_sectors: 0,
            write_sectors: 0,
        };
        let net = NetworkCounters {
            ifindex: 1,
            state: None,
            carrier_changes: None,
            rx_bytes: 0,
            tx_bytes: 0,
        };
        let old = MetricsSnapshot {
            disks: Some(BTreeMap::from([("disk".into(), disk)])),
            ..Default::default()
        };
        let new = MetricsSnapshot {
            disks: Some(BTreeMap::from([(
                "disk".into(),
                DiskCounters {
                    read_sectors: 4,
                    read_ops: 2,
                    ..disk
                },
            )])),
            network: Some(BTreeMap::from([("net".into(), net)])),
            ..Default::default()
        };
        let mut output = Vec::new();
        write_rates(&mut output, &old, &new, Duration::from_secs(2)).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("read 1024.00 B/s (1.00 IOPS)"));
        assert!(output.contains("Rates unavailable"));
        assert!(output.contains("RX 0 bytes | TX 0 bytes"));
    }

    #[test]
    fn sanitizes_mount_names_and_displays_unknown_capacity() {
        let entries = [
            VolumeInfo {
                mount_point: "/test\x1b".into(),
                filesystem: "ext4".into(),
                capacity: FilesystemCapacity::from_blocks(10, 5, 4, 512),
            },
            VolumeInfo {
                mount_point: "/missing".into(),
                filesystem: "ext4".into(),
                capacity: None,
            },
        ];
        let mut output = Vec::new();
        write_volumes(&mut output, &entries).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(!output.contains('\x1b'));
        assert!(output.contains("Capacity: Unavailable"));
        assert!(output.contains("2048 bytes"));
    }
}
