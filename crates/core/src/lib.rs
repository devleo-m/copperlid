//! Platform-independent system information and collector contract.

#![forbid(unsafe_code)]

use std::io;

/// Physical memory measurements in bytes. Missing values are not zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryInfo {
    pub total_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
}

/// A single read-only observation of the local system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    pub os: String,
    pub architecture: String,
    /// Estimated parallelism available to this process, not physical CPU topology.
    pub available_parallelism: Option<usize>,
    pub memory: MemoryInfo,
}

/// Collectors return a snapshot or an explicit collection error.
pub trait SystemCollector {
    fn collect(&self) -> io::Result<SystemInfo>;
}
