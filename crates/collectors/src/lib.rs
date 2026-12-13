//! Platform-specific, read-only adapters and deterministic test fixtures.

#![forbid(unsafe_code)]

use copperlid_core::metrics::{MetricsCollector, MetricsSnapshot};
use copperlid_core::{SystemCollector, SystemInfo};
use std::io;

#[cfg(any(target_os = "linux", test))]
mod linux;

/// Selects the native implementation at compile time.
#[derive(Debug, Default)]
pub struct NativeCollector;

impl SystemCollector for NativeCollector {
    fn collect(&self) -> io::Result<SystemInfo> {
        #[cfg(target_os = "linux")]
        {
            linux::collect()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "native system collection is currently supported only on Linux",
            ))
        }
    }
}

impl MetricsCollector for NativeCollector {
    fn collect_metrics(&self) -> io::Result<MetricsSnapshot> {
        #[cfg(target_os = "linux")]
        {
            Ok(linux::metrics::collect())
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "native metrics collection is currently supported only on Linux",
            ))
        }
    }
}

impl copperlid_core::io_metrics::VolumeCollector for NativeCollector {
    fn collect_volumes(&self) -> io::Result<Vec<copperlid_core::io_metrics::VolumeInfo>> {
        #[cfg(target_os = "linux")]
        {
            linux::volumes::collect()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "native volume collection is currently supported only on Linux",
            ))
        }
    }
}

impl copperlid_core::processes::ProcessCollector for NativeCollector {
    fn collect_processes(&self) -> io::Result<copperlid_core::processes::ProcessSnapshot> {
        #[cfg(target_os = "linux")]
        {
            linux::processes::collect()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "native process collection is currently supported only on Linux",
            ))
        }
    }
}

/// Returns a supplied snapshot without accessing the operating system.
#[derive(Debug)]
pub struct FakeCollector {
    snapshot: SystemInfo,
}

impl FakeCollector {
    pub fn new(snapshot: SystemInfo) -> Self {
        Self { snapshot }
    }
}

impl SystemCollector for FakeCollector {
    fn collect(&self) -> io::Result<SystemInfo> {
        Ok(self.snapshot.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::{CpuInfo, MemoryInfo};

    #[test]
    fn fake_collector_returns_the_same_snapshot() {
        let snapshot = SystemInfo {
            os: "fixture".into(),
            architecture: "x86_64".into(),
            distribution: None,
            kernel_release: None,
            available_parallelism: Some(4),
            cpu: CpuInfo::default(),
            memory: MemoryInfo {
                total_bytes: Some(1024),
                available_bytes: None,
                ..MemoryInfo::default()
            },
            block_devices: None,
        };
        let collector = FakeCollector::new(snapshot.clone());
        assert_eq!(collector.collect().unwrap(), snapshot);
        assert_eq!(collector.collect().unwrap(), snapshot);
    }
}
