//! Linux x86-64 inventory parsers and read-only kernel interfaces.

use copperlid_core::{CacheInfo, CpuInfo};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(target_os = "linux")]
use copperlid_core::BlockDevice;
#[cfg(target_os = "linux")]
use std::{fs, path::Path};

#[derive(Default)]
struct CpuRecord<'a> {
    vendor: Option<&'a str>,
    model: Option<&'a str>,
    package: Option<u32>,
    core: Option<u32>,
}

/// Parse x86 processor records, deduplicating physical cores by package/core pair.
pub(super) fn parse_cpuinfo(input: &str) -> (CpuInfo, Vec<u32>) {
    let mut records = Vec::new();
    let mut ids = BTreeSet::new();
    for block in input.split("\n\n") {
        let mut record = CpuRecord::default();
        let mut id = None;
        for (key, value) in block.lines().filter_map(|line| line.split_once(':')) {
            let value = value.trim();
            match key.trim() {
                "processor" => {
                    if id.is_some() {
                        return (CpuInfo::default(), Vec::new());
                    }
                    let Ok(parsed) = value.parse::<u32>() else {
                        return (CpuInfo::default(), Vec::new());
                    };
                    id = Some(parsed);
                }
                "vendor_id" if !value.is_empty() => record.vendor = Some(value),
                "model name" if !value.is_empty() => record.model = Some(value),
                "physical id" => record.package = value.parse().ok(),
                "core id" => record.core = value.parse().ok(),
                _ => {}
            }
        }
        if let Some(id) = id {
            if !ids.insert(id) {
                return (CpuInfo::default(), Vec::new());
            }
            records.push(record);
        }
    }
    if records.is_empty() {
        return (CpuInfo::default(), Vec::new());
    }
    let vendors = records
        .iter()
        .map(|r| r.vendor)
        .collect::<Option<BTreeSet<_>>>();
    let models = records
        .iter()
        .map(|r| r.model)
        .collect::<Option<BTreeSet<_>>>();
    let packages = records
        .iter()
        .map(|r| r.package)
        .collect::<Option<BTreeSet<_>>>();
    let cores = records
        .iter()
        .map(|r| Some((r.package?, r.core?)))
        .collect::<Option<BTreeSet<_>>>();
    let join = |values: BTreeSet<&str>| values.into_iter().collect::<Vec<_>>().join(" / ");
    let cpu = CpuInfo {
        vendor: vendors.map(join),
        model: models.map(join),
        logical_cpus: Some(records.len()),
        physical_cores: cores.map(|v| v.len()),
        packages: packages.map(|v| v.len()),
        ..CpuInfo::default()
    };
    (cpu, ids.into_iter().collect())
}

/// Parse only PRETTY_NAME; do not source or execute an os-release file.
fn parse_os_name(input: &str) -> Option<String> {
    let value = input
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))?
        .trim();
    let result = if let Some(inner) = value.strip_prefix('"') {
        let inner = inner.strip_suffix('"')?;
        let mut result = String::new();
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => {
                    let escaped = chars.next()?;
                    if !matches!(escaped, '\\' | '"' | '$' | '`') {
                        result.push('\\');
                    }
                    result.push(escaped);
                }
                '"' => return None,
                _ => result.push(ch),
            }
        }
        result
    } else if let Some(inner) = value.strip_prefix('\'') {
        let inner = inner.strip_suffix('\'')?;
        if inner.contains('\'') {
            return None;
        }
        inner.to_owned()
    } else {
        if value.chars().any(char::is_whitespace) {
            return None;
        }
        value.to_owned()
    };
    (!result.is_empty()).then_some(result)
}

fn sectors_to_bytes(sectors: &str) -> Option<u64> {
    sectors.trim().parse::<u64>().ok()?.checked_mul(512)
}

fn parse_cache_bytes(size: &str) -> Option<u64> {
    let size = size.trim();
    let (number, multiplier) = if let Some(n) = size.strip_suffix('K') {
        (n, 1024)
    } else {
        let n = size.strip_suffix('M')?;
        (n, 1024 * 1024)
    };
    number.parse::<u64>().ok()?.checked_mul(multiplier)
}

#[cfg(target_os = "linux")]
pub(super) fn read_text(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(target_os = "linux")]
pub(super) fn read_distribution() -> Option<String> {
    let input = match fs::read_to_string("/etc/os-release") {
        Ok(input) => input,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::read_to_string("/usr/lib/os-release").ok()?
        }
        Err(_) => return None,
    };
    parse_os_name(&input)
}

#[cfg(target_os = "linux")]
pub(super) fn read_max_frequency(ids: &[u32]) -> Option<u64> {
    let mut maximum = None;
    for id in ids {
        let path = format!("/sys/devices/system/cpu/cpu{id}/cpufreq/cpuinfo_max_freq");
        let khz = read_text(Path::new(&path))?.parse::<u64>().ok()?;
        if khz == 0 {
            return None;
        }
        maximum = Some(maximum.map_or(khz, |previous: u64| previous.max(khz)));
    }
    maximum
}

type CacheInstances = BTreeMap<(u32, String, String), u64>;

fn add_cache(
    instances: &mut CacheInstances,
    level: u32,
    kind: String,
    shared: String,
    size: u64,
) -> Option<()> {
    if level == 0 || size == 0 {
        return None;
    }
    let previous = instances.insert((level, kind, shared), size);
    if previous.is_some_and(|old| old != size) {
        return None;
    }
    Some(())
}

fn summarize_caches(instances: CacheInstances) -> Option<Vec<CacheInfo>> {
    if instances.is_empty() {
        return None;
    }
    let mut totals = BTreeMap::<(u32, String), (usize, u64)>::new();
    for ((level, kind, _), bytes) in instances {
        let total = totals.entry((level, kind)).or_default();
        total.0 = total.0.checked_add(1)?;
        total.1 = total.1.checked_add(bytes)?;
    }
    Some(
        totals
            .into_iter()
            .map(|((level, kind), (instances, total_bytes))| CacheInfo {
                level,
                kind,
                instances,
                total_bytes,
            })
            .collect(),
    )
}

#[cfg(target_os = "linux")]
pub(super) fn read_caches(ids: &[u32]) -> Option<Vec<CacheInfo>> {
    // Sibling logical CPUs can share a single cache. Never sum per-CPU entries directly.
    let mut instances = CacheInstances::new();
    for id in ids {
        let root = format!("/sys/devices/system/cpu/cpu{id}/cache");
        let mut found = false;
        for entry in fs::read_dir(root).ok()? {
            let entry = entry.ok()?;
            if !entry.file_name().to_string_lossy().starts_with("index") {
                continue;
            }
            found = true;
            let path = entry.path();
            let level = read_text(&path.join("level"))?.parse::<u32>().ok()?;
            let kind = read_text(&path.join("type"))?;
            let shared = read_text(&path.join("shared_cpu_list"))?;
            let size = parse_cache_bytes(&read_text(&path.join("size"))?)?;
            add_cache(&mut instances, level, kind, shared, size)?;
        }
        if !found {
            return None;
        }
    }
    summarize_caches(instances)
}

#[cfg(target_os = "linux")]
fn read_flag(path: &Path) -> Option<bool> {
    match read_text(path)?.as_str() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
pub(super) fn read_block_devices(root: &Path) -> Option<Vec<BlockDevice>> {
    let mut devices = Vec::new();
    for entry in fs::read_dir(root).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        // Exclude loop and RAM disks by kernel name; keep logical devices such as dm and md.
        if name.starts_with("loop") || name.starts_with("ram") {
            continue;
        }
        let path = entry.path();
        devices.push(BlockDevice {
            name,
            size_bytes: read_text(&path.join("size")).and_then(|s| sectors_to_bytes(&s)),
            rotational: read_flag(&path.join("queue/rotational")),
            removable: read_flag(&path.join("removable")),
        });
    }
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    Some(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_cores_across_packages_and_smt_siblings() {
        let text = "processor: 0\nvendor_id: Test\nmodel name: Example\nphysical id: 0\ncore id: 0\n\nprocessor: 1\nvendor_id: Test\nmodel name: Example\nphysical id: 0\ncore id: 0\n\nprocessor: 2\nvendor_id: Test\nmodel name: Other\nphysical id: 1\ncore id: 0\n";
        let (cpu, ids) = parse_cpuinfo(text);
        assert_eq!(ids, vec![0, 1, 2]);
        assert_eq!(cpu.logical_cpus, Some(3));
        assert_eq!(cpu.physical_cores, Some(2));
        assert_eq!(cpu.packages, Some(2));
        assert_eq!(cpu.vendor.as_deref(), Some("Test"));
        assert_eq!(cpu.model.as_deref(), Some("Example / Other"));
    }

    #[test]
    fn incomplete_topology_is_not_guessed() {
        let (cpu, _) = parse_cpuinfo(
            "processor: 0\nphysical id: 0\ncore id: 1\n\nprocessor: 1\nphysical id: 0\n",
        );
        assert_eq!(cpu.logical_cpus, Some(2));
        assert_eq!(cpu.physical_cores, None);
        assert_eq!(cpu.model, None);
    }

    #[test]
    fn rejects_duplicate_or_malformed_processor_ids() {
        for input in [
            "processor: 0\n\nprocessor: 0\n",
            "processor: x\n",
            "processor: 0\nprocessor: 1\n",
        ] {
            assert_eq!(parse_cpuinfo(input), (CpuInfo::default(), vec![]));
        }
    }

    #[test]
    fn parses_distribution_without_execution() {
        assert_eq!(
            parse_os_name("NAME=Linux\nPRETTY_NAME=\"Example Linux\"\n").as_deref(),
            Some("Example Linux")
        );
        assert_eq!(
            parse_os_name("PRETTY_NAME='Test OS'\n").as_deref(),
            Some("Test OS")
        );
        assert_eq!(
            parse_os_name("PRETTY_NAME=\"Test \\\"OS\\\"\"\n").as_deref(),
            Some("Test \"OS\"")
        );
        assert_eq!(parse_os_name("NAME=Linux\n"), None);
        assert_eq!(parse_os_name("PRETTY_NAME=\"unfinished"), None);
    }

    #[test]
    fn deduplicates_shared_caches_and_rejects_conflicting_sizes() {
        let mut instances = CacheInstances::new();
        for shared in ["0-1", "0-1", "2-3"] {
            add_cache(
                &mut instances,
                2,
                "Unified".into(),
                shared.into(),
                512 * 1024,
            )
            .unwrap();
        }
        let totals = summarize_caches(instances.clone()).unwrap();
        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0].instances, 2);
        assert_eq!(totals[0].total_bytes, 1024 * 1024);
        assert!(add_cache(&mut instances, 2, "Unified".into(), "0-1".into(), 1).is_none());
        assert!(summarize_caches(CacheInstances::new()).is_none());
    }

    #[test]
    fn converts_sectors_and_cache_units_safely() {
        assert_eq!(sectors_to_bytes("2\n"), Some(1024));
        assert_eq!(sectors_to_bytes("0"), Some(0));
        assert_eq!(sectors_to_bytes("18446744073709551615"), None);
        assert_eq!(sectors_to_bytes("bad"), None);
        assert_eq!(parse_cache_bytes("32K"), Some(32768));
        assert_eq!(parse_cache_bytes("16M"), Some(16777216));
        assert_eq!(parse_cache_bytes("8B"), None);
        assert_eq!(parse_cache_bytes("18446744073709551615K"), None);
    }
}
