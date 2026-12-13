//! Platform-independent system inventory and collector contract.

#![forbid(unsafe_code)]

pub mod io_metrics;
pub mod metrics;
pub mod processes;

use std::io;

/// Memory measurements in bytes. Missing values are not zero.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MemoryInfo {
    pub total_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    pub swap_total_bytes: Option<u64>,
    pub swap_free_bytes: Option<u64>,
}

/// Sum of distinct cache instances of the same level and kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheInfo {
    pub level: u32,
    pub kind: String,
    pub instances: usize,
    pub total_bytes: u64,
}

/// CPU inventory as reported by the operating system, not necessarily host hardware.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CpuInfo {
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub logical_cpus: Option<usize>,
    pub physical_cores: Option<usize>,
    pub packages: Option<usize>,
    /// Highest hardware maximum reported by CPU frequency drivers, in kHz.
    pub max_frequency_khz: Option<u64>,
    pub caches: Option<Vec<CacheInfo>>,
}

/// A whole block device exposed by the kernel. Devices may overlap logically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockDevice {
    pub name: String,
    pub size_bytes: Option<u64>,
    pub rotational: Option<bool>,
    pub removable: Option<bool>,
}

/// A single read-only observation of the local system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    pub os: String,
    pub architecture: String,
    pub distribution: Option<String>,
    pub kernel_release: Option<String>,
    /// Estimated parallelism available to this process, not physical CPU topology.
    pub available_parallelism: Option<usize>,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    /// None means inventory unavailable; an empty list means no matching devices.
    pub block_devices: Option<Vec<BlockDevice>>,
}

/// Collectors return a snapshot or an explicit collection error.
pub trait SystemCollector {
    fn collect(&self) -> io::Result<SystemInfo>;
}
