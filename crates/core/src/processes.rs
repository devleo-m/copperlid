//! Process identity, sampling and parent relationships.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    time::Instant,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub start_ticks: u64,
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub identity: ProcessIdentity,
    pub parent_pid: u32,
    pub name: String,
    pub state: char,
    pub real_uid: Option<u32>,
    pub resident_bytes: Option<u64>,
    pub age_seconds: Option<f64>,
    pub cpu_ticks: u64,
    pub observed_at: Instant,
}

impl ProcessInfo {
    /// 100% represents one logical CPU; multithreaded processes can exceed it.
    pub fn cpu_percent_since(&self, old: &Self, ticks_per_second: u64) -> Option<f64> {
        if self.identity != old.identity || ticks_per_second == 0 {
            return None;
        }
        let elapsed = self
            .observed_at
            .checked_duration_since(old.observed_at)?
            .as_secs_f64();
        if elapsed == 0.0 {
            return None;
        }
        let delta = self.cpu_ticks.checked_sub(old.cpu_ticks)?;
        Some(delta as f64 / ticks_per_second as f64 / elapsed * 100.0)
    }
}

#[derive(Debug, Clone)]
pub struct ProcessSnapshot {
    pub processes: BTreeMap<u32, ProcessInfo>,
    pub ticks_per_second: u64,
    /// Number of visible PID entries that disappeared or could not be read.
    pub skipped: usize,
}

pub trait ProcessCollector {
    fn collect_processes(&self) -> io::Result<ProcessSnapshot>;
}

/// Parent edges are best effort: a newer process cannot be an older one's parent.
/// Walk iteratively, including orphans and cycles once, in deterministic PID order.
pub fn tree_order(processes: &BTreeMap<u32, ProcessInfo>) -> Vec<(u32, usize)> {
    let mut children = BTreeMap::<u32, Vec<u32>>::new();
    let mut roots = Vec::new();
    for (&pid, process) in processes {
        let parent = process.parent_pid;
        if parent != pid
            && processes
                .get(&parent)
                .is_some_and(|p| p.identity.start_ticks <= process.identity.start_ticks)
        {
            children.entry(parent).or_default().push(pid);
        } else {
            roots.push(pid);
        }
    }
    let mut visited = BTreeSet::new();
    let mut result = Vec::with_capacity(processes.len());
    for root in roots.into_iter().chain(processes.keys().copied()) {
        let mut stack = vec![(root, 0usize)];
        while let Some((pid, depth)) = stack.pop() {
            if !visited.insert(pid) {
                continue;
            }
            result.push((pid, depth));
            if let Some(ids) = children.get(&pid) {
                stack.extend(ids.iter().rev().map(|&id| (id, depth.saturating_add(1))));
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn process(pid: u32, parent_pid: u32, start_ticks: u64) -> ProcessInfo {
        ProcessInfo {
            identity: ProcessIdentity { pid, start_ticks },
            parent_pid,
            name: "fixture".into(),
            state: 'S',
            real_uid: Some(1000),
            resident_bytes: Some(0),
            age_seconds: Some(1.0),
            cpu_ticks: 10,
            observed_at: Instant::now(),
        }
    }

    #[test]
    fn calculates_multicore_cpu_and_zero() {
        let old = process(1, 0, 1);
        let mut new = old.clone();
        new.observed_at += Duration::from_secs(2);
        assert_eq!(new.cpu_percent_since(&old, 100), Some(0.0));
        new.cpu_ticks += 400;
        assert_eq!(new.cpu_percent_since(&old, 100), Some(200.0));
    }

    #[test]
    fn rejects_reused_pid_reset_and_invalid_time() {
        let old = process(1, 0, 1);
        let mut new = old.clone();
        assert_eq!(new.cpu_percent_since(&old, 100), None);
        new.observed_at += Duration::from_secs(1);
        assert_eq!(new.cpu_percent_since(&old, 0), None);
        new.cpu_ticks = 0;
        assert_eq!(new.cpu_percent_since(&old, 100), None);
        new.cpu_ticks = 100;
        new.identity.start_ticks = 2;
        assert_eq!(new.cpu_percent_since(&old, 100), None);
    }

    #[test]
    fn orders_tree_with_orphans_and_newer_parents() {
        let processes = BTreeMap::from([
            (1, process(1, 0, 1)),
            (2, process(2, 1, 2)),
            (3, process(3, 2, 3)),
            (4, process(4, 99, 1)),
            (5, process(5, 3, 1)),
        ]);
        assert_eq!(
            tree_order(&processes),
            vec![(1, 0), (2, 1), (3, 2), (4, 0), (5, 0)]
        );
    }

    #[test]
    fn cycles_and_self_parent_do_not_loop() {
        let processes = BTreeMap::from([
            (1, process(1, 2, 1)),
            (2, process(2, 1, 1)),
            (3, process(3, 3, 1)),
        ]);
        let order = tree_order(&processes);
        assert_eq!(order.len(), 3);
        assert_eq!(
            order.iter().map(|(pid, _)| *pid).collect::<BTreeSet<_>>(),
            BTreeSet::from([1, 2, 3])
        );
    }
}
