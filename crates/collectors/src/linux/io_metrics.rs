//! Read-only Linux block and interface statistics.

use copperlid_core::io_metrics::DiskCounters;

#[cfg(target_os = "linux")]
use {
    copperlid_core::io_metrics::NetworkCounters,
    std::{collections::BTreeMap, fs, path::Path},
};

fn parse_disk_stat(input: &str, sequence: Option<u64>) -> Option<DiskCounters> {
    let mut fields = input.split_whitespace();
    let mut values = [0u64; 11];
    for value in &mut values {
        *value = fields.next()?.parse().ok()?;
    }
    Some(DiskCounters {
        sequence,
        read_ops: values[0],
        read_sectors: values[2],
        write_ops: values[4],
        write_sectors: values[6],
    })
}

#[cfg(target_os = "linux")]
fn read_number<T: std::str::FromStr>(path: &Path) -> Option<T> {
    super::inventory::read_text(path)?.parse().ok()
}

#[cfg(target_os = "linux")]
pub(super) fn read_disks(root: &Path) -> Option<BTreeMap<String, DiskCounters>> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(root).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if name.starts_with("loop") || name.starts_with("ram") {
            continue;
        }
        let path = entry.path();
        let sequence = read_number(&path.join("diskseq"));
        let counters = fs::read_to_string(path.join("stat"))
            .ok()
            .and_then(|text| parse_disk_stat(&text, sequence));
        if let Some(counters) = counters.filter(|_| sequence == read_number(&path.join("diskseq")))
        {
            result.insert(name, counters);
        }
    }
    Some(result)
}

#[cfg(target_os = "linux")]
fn read_interface(path: &Path) -> Option<NetworkCounters> {
    let ifindex = read_number(&path.join("ifindex"))?;
    let state = super::inventory::read_text(&path.join("operstate"));
    let carrier_changes = read_number(&path.join("carrier_changes"));
    let rx_bytes = read_number(&path.join("statistics/rx_bytes"))?;
    let tx_bytes = read_number(&path.join("statistics/tx_bytes"))?;
    if Some(ifindex) != read_number(&path.join("ifindex"))
        || state != super::inventory::read_text(&path.join("operstate"))
        || carrier_changes != read_number(&path.join("carrier_changes"))
    {
        return None;
    }
    Some(NetworkCounters {
        ifindex,
        state,
        carrier_changes,
        rx_bytes,
        tx_bytes,
    })
}

#[cfg(target_os = "linux")]
pub(super) fn read_network(root: &Path) -> Option<BTreeMap<String, NetworkCounters>> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(root).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if let Some(counters) = read_interface(&entry.path()) {
            result.insert(name, counters);
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kernel_disk_fields_without_counting_merges() {
        let parsed = parse_disk_stat("10 99 100 0 20 99 200 0 0 0 0 999", Some(7)).unwrap();
        assert_eq!(
            parsed,
            DiskCounters {
                sequence: Some(7),
                read_ops: 10,
                write_ops: 20,
                read_sectors: 100,
                write_sectors: 200
            }
        );
    }

    #[test]
    fn rejects_short_or_invalid_disk_stats() {
        assert!(parse_disk_stat("1 2 3", None).is_none());
        assert!(parse_disk_stat("1 0 invalid 0 1 0 1 0 0 0 0", None).is_none());
    }
}
