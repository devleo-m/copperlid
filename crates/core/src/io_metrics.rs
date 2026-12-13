//! Storage, network and filesystem measurements independent of platform APIs.

use std::{io, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskCounters {
    pub sequence: Option<u64>,
    pub read_ops: u64,
    pub write_ops: u64,
    pub read_sectors: u64,
    pub write_sectors: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiskRates {
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
    pub read_ops_per_sec: f64,
    pub write_ops_per_sec: f64,
}

impl DiskCounters {
    pub fn rates_since(self, old: Self, elapsed: Duration) -> Option<DiskRates> {
        if self.sequence.is_none() || self.sequence != old.sequence || elapsed.is_zero() {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        Some(DiskRates {
            read_bytes_per_sec: self.read_sectors.checked_sub(old.read_sectors)? as f64 * 512.0
                / seconds,
            write_bytes_per_sec: self.write_sectors.checked_sub(old.write_sectors)? as f64 * 512.0
                / seconds,
            read_ops_per_sec: self.read_ops.checked_sub(old.read_ops)? as f64 / seconds,
            write_ops_per_sec: self.write_ops.checked_sub(old.write_ops)? as f64 / seconds,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkCounters {
    pub ifindex: u32,
    pub state: Option<String>,
    pub carrier_changes: Option<u64>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkRates {
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
}

impl NetworkCounters {
    pub fn rates_since(&self, old: &Self, elapsed: Duration) -> Option<NetworkRates> {
        if self.ifindex != old.ifindex
            || self.state != old.state
            || self.carrier_changes != old.carrier_changes
            || elapsed.is_zero()
        {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        Some(NetworkRates {
            rx_bytes_per_sec: self.rx_bytes.checked_sub(old.rx_bytes)? as f64 / seconds,
            tx_bytes_per_sec: self.tx_bytes.checked_sub(old.tx_bytes)? as f64 / seconds,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilesystemCapacity {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub free_bytes: u64,
}

impl FilesystemCapacity {
    pub fn from_blocks(blocks: u64, free: u64, available: u64, fragment_size: u64) -> Option<Self> {
        if fragment_size == 0 || available > free || free > blocks {
            return None;
        }
        Some(Self {
            total_bytes: blocks.checked_mul(fragment_size)?,
            used_bytes: blocks.checked_sub(free)?.checked_mul(fragment_size)?,
            available_bytes: available.checked_mul(fragment_size)?,
            free_bytes: free.checked_mul(fragment_size)?,
        })
    }

    /// Same denominator as df: used plus space available to unprivileged users.
    pub fn utilization(self) -> Option<f64> {
        let denominator = self.used_bytes.checked_add(self.available_bytes)?;
        if denominator == 0 {
            return None;
        }
        Some(self.used_bytes as f64 / denominator as f64 * 100.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    pub mount_point: String,
    pub filesystem: String,
    pub capacity: Option<FilesystemCapacity>,
}

/// Explicit one-shot filesystem query, separate from periodic metrics.
pub trait VolumeCollector {
    fn collect_volumes(&self) -> io::Result<Vec<VolumeInfo>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_rates_use_sector_units_and_elapsed_time() {
        let old = DiskCounters {
            sequence: Some(1),
            read_ops: 10,
            write_ops: 20,
            read_sectors: 100,
            write_sectors: 200,
        };
        let new = DiskCounters {
            read_ops: 14,
            write_ops: 22,
            read_sectors: 108,
            write_sectors: 204,
            ..old
        };
        let rates = new.rates_since(old, Duration::from_secs(2)).unwrap();
        assert_eq!(rates.read_bytes_per_sec, 2048.0);
        assert_eq!(rates.write_bytes_per_sec, 1024.0);
        assert_eq!(rates.read_ops_per_sec, 2.0);
        assert_eq!(rates.write_ops_per_sec, 1.0);
    }

    #[test]
    fn rejects_disk_resets_and_identity_changes() {
        let old = DiskCounters {
            sequence: Some(1),
            read_ops: 10,
            write_ops: 20,
            read_sectors: 100,
            write_sectors: 200,
        };
        let elapsed = Duration::from_secs(1);
        assert_eq!(old.rates_since(old, elapsed).unwrap().read_ops_per_sec, 0.0);
        assert!(
            DiskCounters { read_ops: 9, ..old }
                .rates_since(old, elapsed)
                .is_none()
        );
        assert!(
            DiskCounters {
                sequence: Some(2),
                ..old
            }
            .rates_since(old, elapsed)
            .is_none()
        );
        assert!(
            DiskCounters {
                sequence: None,
                ..old
            }
            .rates_since(old, elapsed)
            .is_none()
        );
        assert!(old.rates_since(old, Duration::ZERO).is_none());
    }

    #[test]
    fn network_rates_reject_resets_and_link_changes() {
        let old = NetworkCounters {
            ifindex: 2,
            state: Some("up".into()),
            carrier_changes: Some(1),
            rx_bytes: 100,
            tx_bytes: 200,
        };
        let new = NetworkCounters {
            rx_bytes: 300,
            tx_bytes: 300,
            ..old.clone()
        };
        let elapsed = Duration::from_secs(2);
        assert_eq!(
            new.rates_since(&old, elapsed),
            Some(NetworkRates {
                rx_bytes_per_sec: 100.0,
                tx_bytes_per_sec: 50.0
            })
        );
        assert!(
            NetworkCounters {
                ifindex: 3,
                ..new.clone()
            }
            .rates_since(&old, elapsed)
            .is_none()
        );
        assert!(
            NetworkCounters {
                rx_bytes: 99,
                ..new.clone()
            }
            .rates_since(&old, elapsed)
            .is_none()
        );
        assert!(
            NetworkCounters {
                state: Some("down".into()),
                ..new.clone()
            }
            .rates_since(&old, elapsed)
            .is_none()
        );
        assert!(
            NetworkCounters {
                carrier_changes: Some(2),
                ..new.clone()
            }
            .rates_since(&old, elapsed)
            .is_none()
        );
        assert!(new.rates_since(&old, Duration::ZERO).is_none());
    }

    #[test]
    fn filesystem_reservations_are_not_used_space() {
        let cap = FilesystemCapacity::from_blocks(100, 30, 20, 4096).unwrap();
        assert_eq!(cap.total_bytes, 409600);
        assert_eq!(cap.used_bytes, 286720);
        assert_eq!(cap.available_bytes, 81920);
        assert_eq!(cap.free_bytes, 122880);
        assert!((cap.utilization().unwrap() - 77.7777777778).abs() < 1e-8);
    }

    #[test]
    fn rejects_invalid_capacity_and_overflow() {
        assert!(FilesystemCapacity::from_blocks(1, 2, 1, 512).is_none());
        assert!(FilesystemCapacity::from_blocks(2, 1, 2, 512).is_none());
        assert!(FilesystemCapacity::from_blocks(1, 1, 1, 0).is_none());
        assert!(FilesystemCapacity::from_blocks(u64::MAX, 0, 0, 512).is_none());
        assert_eq!(
            FilesystemCapacity::from_blocks(0, 0, 0, 512)
                .unwrap()
                .utilization(),
            None
        );
    }
}
