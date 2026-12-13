//! Linux inventory and memory collection using procfs and sysfs.

mod inventory;
mod io_metrics;
pub(super) mod metrics;
pub(crate) mod processes;
pub(crate) mod volumes;

use copperlid_core::MemoryInfo;
use std::io;

#[cfg(target_os = "linux")]
pub(super) fn collect() -> io::Result<copperlid_core::SystemInfo> {
    use std::{env, fs, thread};

    let meminfo = fs::read_to_string("/proc/meminfo")?;
    let (mut cpu, ids) = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .map_or_else(Default::default, |input| inventory::parse_cpuinfo(&input));
    cpu.max_frequency_khz = inventory::read_max_frequency(&ids);
    cpu.caches = inventory::read_caches(&ids);
    Ok(copperlid_core::SystemInfo {
        os: env::consts::OS.into(),
        architecture: env::consts::ARCH.into(),
        distribution: inventory::read_distribution(),
        kernel_release: inventory::read_text(std::path::Path::new("/proc/sys/kernel/osrelease")),
        cpu,
        block_devices: inventory::read_block_devices(std::path::Path::new("/sys/block")),
        available_parallelism: thread::available_parallelism().ok().map(|n| n.get()),
        memory: parse_meminfo(&meminfo)?,
    })
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Linux reports these fields in units of 1024 bytes, labeled kB.
fn parse_meminfo(input: &str) -> io::Result<MemoryInfo> {
    let mut memory = MemoryInfo::default();

    for line in input.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let field = match key {
            "MemTotal" => &mut memory.total_bytes,
            "MemAvailable" => &mut memory.available_bytes,
            "SwapTotal" => &mut memory.swap_total_bytes,
            "SwapFree" => &mut memory.swap_free_bytes,
            _ => continue,
        };
        if field.is_some() {
            return Err(invalid_data("duplicate memory field"));
        }
        let mut parts = value.split_whitespace();
        let kib: u64 = parts
            .next()
            .and_then(|part| part.parse().ok())
            .ok_or_else(|| invalid_data("invalid memory value"))?;
        if parts.next() != Some("kB") || parts.next().is_some() {
            return Err(invalid_data("invalid memory unit or format"));
        }
        *field = Some(
            kib.checked_mul(1024)
                .ok_or_else(|| invalid_data("memory value overflow"))?,
        );
    }
    Ok(memory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_kernel_units_to_bytes() {
        let result = parse_meminfo("MemTotal: 8192 kB\nMemAvailable: 2048 kB\n").unwrap();
        assert_eq!(result.total_bytes, Some(8 * 1024 * 1024));
        assert_eq!(result.available_bytes, Some(2 * 1024 * 1024));
    }

    #[test]
    fn distinguishes_missing_from_zero() {
        let result = parse_meminfo("MemAvailable: 0 kB\n").unwrap();
        assert_eq!(result.total_bytes, None);
        assert_eq!(result.available_bytes, Some(0));
    }

    #[test]
    fn ignores_unrelated_fields() {
        let result = parse_meminfo("HugePages_Total: 0\nMemFree: 10 kB\n").unwrap();
        assert_eq!(result.total_bytes, None);
        assert_eq!(result.available_bytes, None);
    }

    #[test]
    fn parses_swap_and_preserves_zero() {
        let result = parse_meminfo("SwapTotal: 4096 kB\nSwapFree: 0 kB\n").unwrap();
        assert_eq!(result.swap_total_bytes, Some(4 * 1024 * 1024));
        assert_eq!(result.swap_free_bytes, Some(0));
        assert_eq!(result.total_bytes, None);
    }

    #[test]
    fn rejects_invalid_input() {
        for input in [
            "MemTotal: abc kB",
            "MemTotal: 42 MB",
            "MemTotal: 42",
            "MemTotal: 42 kB extra",
            "MemTotal: 1 kB\nMemTotal: 2 kB",
            "MemTotal: 18446744073709551615 kB",
        ] {
            assert_eq!(
                parse_meminfo(input).unwrap_err().kind(),
                io::ErrorKind::InvalidData,
                "{input}"
            );
        }
    }
}
