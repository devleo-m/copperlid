//! Sampling contracts and platform-independent metric calculations.

use crate::MemoryInfo;
use std::{collections::BTreeMap, io};

/// CPU time counters in a common unit: user, nice, system, idle, iowait,
/// irq, softirq, steal. Guest time must already be included in user/nice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuCounters(pub [u64; 8]);

impl CpuCounters {
    /// Non-idle percentage (including steal) across two observations.
    /// Any decreasing counter or zero/overflowing total invalidates the interval.
    pub fn utilization_since(self, previous: Self) -> Option<f64> {
        let mut total = 0u64;
        let mut idle = 0u64;
        for (index, (current, old)) in self.0.into_iter().zip(previous.0).enumerate() {
            let delta = current.checked_sub(old)?;
            total = total.checked_add(delta)?;
            if matches!(index, 3 | 4) {
                idle = idle.checked_add(delta)?;
            }
        }
        percentage(total.checked_sub(idle)?, total)
    }
}

/// Aggregate CPU time and counters keyed by reported logical CPU ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuTimes {
    pub total: CpuCounters,
    pub logical: BTreeMap<u32, CpuCounters>,
}

impl CpuTimes {
    /// Avoid comparing aggregate counters across a topology change.
    pub fn total_utilization_since(&self, previous: &Self) -> Option<f64> {
        if !self.logical.keys().eq(previous.logical.keys()) {
            return None;
        }
        self.total.utilization_since(previous.total)
    }

    /// A newly observed CPU has no baseline and therefore no percentage yet.
    pub fn logical_utilization_since(&self, previous: &Self, id: u32) -> Option<f64> {
        self.logical
            .get(&id)?
            .utilization_since(*previous.logical.get(&id)?)
    }
}

/// Raw observation. Independent sources may be unavailable independently.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MetricsSnapshot {
    pub cpu: Option<CpuTimes>,
    pub memory: Option<MemoryInfo>,
    pub disks: Option<BTreeMap<String, crate::io_metrics::DiskCounters>>,
    pub network: Option<BTreeMap<String, crate::io_metrics::NetworkCounters>>,
}

/// Lightweight sampling contract; no inventory traversal or sleep here.
pub trait MetricsCollector {
    fn collect_metrics(&self) -> io::Result<MetricsSnapshot>;
}

/// Used quantity and percentage, with explicit absence for invalid inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapacityUsage {
    pub used_bytes: Option<u64>,
    pub percent: Option<f64>,
}

impl CapacityUsage {
    pub fn from_total_available(total: Option<u64>, available: Option<u64>) -> Self {
        let used_bytes = total.zip(available).and_then(|(t, a)| t.checked_sub(a));
        let percent = used_bytes.zip(total).and_then(|(u, t)| percentage(u, t));
        Self {
            used_bytes,
            percent,
        }
    }
}

fn percentage(part: u64, total: u64) -> Option<f64> {
    if total == 0 || part > total {
        return None;
    }
    Some((part as f64 / total as f64) * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_cpu_delta_with_iowait_and_steal() {
        let old = CpuCounters([100, 0, 50, 200, 10, 0, 0, 0]);
        let new = CpuCounters([130, 0, 60, 240, 20, 0, 0, 10]);
        assert_eq!(new.utilization_since(old), Some(50.0));
    }

    #[test]
    fn accepts_idle_and_busy_extremes() {
        let zero = CpuCounters([0; 8]);
        assert_eq!(
            CpuCounters([0, 0, 0, 10, 0, 0, 0, 0]).utilization_since(zero),
            Some(0.0)
        );
        assert_eq!(
            CpuCounters([10, 0, 0, 0, 0, 0, 0, 0]).utilization_since(zero),
            Some(100.0)
        );
    }

    #[test]
    fn rejects_reset_no_progress_and_overflow() {
        let zero = CpuCounters([0; 8]);
        let old = CpuCounters([1, 0, 0, 1, 10, 0, 0, 0]);
        let reset = CpuCounters([100, 0, 0, 100, 9, 0, 0, 0]);
        assert_eq!(reset.utilization_since(old), None);
        assert_eq!(old.utilization_since(old), None);
        assert_eq!(CpuCounters([u64::MAX; 8]).utilization_since(zero), None);
    }

    #[test]
    fn matches_cpu_ids_and_invalidates_changed_aggregate() {
        let zero = CpuCounters([0; 8]);
        let busy = CpuCounters([10, 0, 0, 0, 0, 0, 0, 0]);
        let old = CpuTimes {
            total: zero,
            logical: BTreeMap::from([(0, zero), (2, zero)]),
        };
        let new = CpuTimes {
            total: busy,
            logical: BTreeMap::from([(2, busy), (3, busy)]),
        };
        assert_eq!(new.total_utilization_since(&old), None);
        assert_eq!(new.logical_utilization_since(&old, 2), Some(100.0));
        assert_eq!(new.logical_utilization_since(&old, 3), None);
        assert_eq!(new.logical_utilization_since(&old, 0), None);
    }

    #[test]
    fn accepts_stable_aggregate() {
        let zero = CpuCounters([0; 8]);
        let busy = CpuCounters([10, 0, 0, 0, 0, 0, 0, 0]);
        let old = CpuTimes {
            total: zero,
            logical: BTreeMap::from([(0, zero)]),
        };
        let new = CpuTimes {
            total: busy,
            logical: BTreeMap::from([(0, busy)]),
        };
        assert_eq!(new.total_utilization_since(&old), Some(100.0));
    }

    #[test]
    fn handles_memory_and_swap_edge_cases() {
        let usage = CapacityUsage::from_total_available(Some(100), Some(25));
        assert_eq!(usage.used_bytes, Some(75));
        assert_eq!(usage.percent, Some(75.0));
        let no_swap = CapacityUsage::from_total_available(Some(0), Some(0));
        assert_eq!(no_swap.used_bytes, Some(0));
        assert_eq!(no_swap.percent, None);
        for (total, available) in [(None, Some(1)), (Some(1), None), (Some(1), Some(2))] {
            let usage = CapacityUsage::from_total_available(total, available);
            assert_eq!(usage.used_bytes, None);
            assert_eq!(usage.percent, None);
        }
        assert_eq!(
            CapacityUsage::from_total_available(Some(100), Some(100)).percent,
            Some(0.0)
        );
    }
}
