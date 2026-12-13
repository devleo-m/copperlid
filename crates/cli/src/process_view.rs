//! Finite process listing and best-effort parent tree.

use copperlid_core::processes::{ProcessCollector, ProcessInfo, ProcessSnapshot, tree_order};
use std::{
    cmp::Ordering,
    io::{self, Write},
    thread,
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sort {
    Cpu,
    Memory,
    Pid,
}

impl Sort {
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "cpu" => Some(Self::Cpu),
            "memory" => Some(Self::Memory),
            "pid" => Some(Self::Pid),
            _ => None,
        }
    }
}

fn descending<T>(a: Option<T>, b: Option<T>, cmp: impl FnOnce(T, T) -> Ordering) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => cmp(b, a),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn cpu_usage(
    process: &ProcessInfo,
    old: &ProcessSnapshot,
    current: &ProcessSnapshot,
) -> Option<f64> {
    if old.ticks_per_second != current.ticks_per_second {
        return None;
    }
    process.cpu_percent_since(
        old.processes.get(&process.identity.pid)?,
        current.ticks_per_second,
    )
}

fn matches(process: &ProcessInfo, query: &str) -> bool {
    if let Ok(pid) = query.parse::<u32>() {
        return process.identity.pid == pid;
    }
    process.name.to_lowercase().contains(&query.to_lowercase())
}

fn write_list(
    out: &mut impl Write,
    old: &ProcessSnapshot,
    current: &ProcessSnapshot,
    sort: Sort,
    query: Option<&str>,
) -> io::Result<()> {
    let mut rows: Vec<_> = current
        .processes
        .values()
        .filter(|process| query.is_none_or(|q| matches(process, q)))
        .map(|process| (process, cpu_usage(process, old, current)))
        .collect();
    rows.sort_by(|(a, ac), (b, bc)| {
        let order = match sort {
            Sort::Cpu => descending(*ac, *bc, |x, y| x.total_cmp(&y)),
            Sort::Memory => descending(a.resident_bytes, b.resident_bytes, |x, y| x.cmp(&y)),
            Sort::Pid => Ordering::Equal,
        };
        order.then_with(|| a.identity.pid.cmp(&b.identity.pid))
    });
    writeln!(out, "Copperlid — Process sample")?;
    writeln!(
        out,
        "Read-only | Local | Offline | CPU: 100% = one logical CPU"
    )?;
    writeln!(
        out,
        "Visible: {} | Skipped: {} | Matching: {} | Showing: {}",
        current.processes.len(),
        current.skipped,
        rows.len(),
        rows.len().min(30)
    )?;
    writeln!(out, "PID PPID UID STATE CPU% RSS_BYTES AGE_SECONDS NAME")?;
    for (p, cpu) in rows.into_iter().take(30) {
        let cpu = cpu.map_or_else(|| "Unavailable".into(), |v| format!("{v:.2}"));
        let age = p
            .age_seconds
            .map_or_else(|| "Unavailable".into(), |v| format!("{v:.1}"));
        let uid = p
            .real_uid
            .map_or_else(|| "Unavailable".into(), |v| v.to_string());
        let rss = p
            .resident_bytes
            .map_or_else(|| "Unavailable".into(), |v| v.to_string());
        writeln!(
            out,
            "{} {} {uid} {} {cpu} {rss} {age} {}",
            p.identity.pid,
            p.parent_pid,
            p.state,
            super::safe_text(Some(&p.name))
        )?;
    }
    Ok(())
}

pub(super) fn run(
    collector: &impl ProcessCollector,
    sort: Sort,
    query: Option<&str>,
    out: &mut impl Write,
) -> io::Result<()> {
    let old = collector.collect_processes()?;
    thread::sleep(Duration::from_secs(1));
    let current = collector.collect_processes()?;
    write_list(out, &old, &current, sort, query)
}

fn write_tree(out: &mut impl Write, snapshot: &ProcessSnapshot) -> io::Result<()> {
    writeln!(out, "Copperlid — Process tree")?;
    writeln!(
        out,
        "Read-only | Local | Offline | Parent relationships are best effort"
    )?;
    writeln!(
        out,
        "Visible: {} | Skipped: {}",
        snapshot.processes.len(),
        snapshot.skipped
    )?;
    for (pid, depth) in tree_order(&snapshot.processes) {
        let p = &snapshot.processes[&pid];
        let indent = "  ".repeat(depth.min(32));
        let marker = if depth > 32 { "... " } else { "" };
        writeln!(
            out,
            "{indent}{marker}{pid} (PPID {}) [{}] {}",
            p.parent_pid,
            p.state,
            super::safe_text(Some(&p.name))
        )?;
    }
    Ok(())
}

pub(super) fn tree(collector: &impl ProcessCollector, out: &mut impl Write) -> io::Result<()> {
    write_tree(out, &collector.collect_processes()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::processes::ProcessIdentity;
    use std::{collections::BTreeMap, time::Instant};

    fn process(pid: u32, name: &str, rss: Option<u64>, at: Instant) -> ProcessInfo {
        ProcessInfo {
            identity: ProcessIdentity {
                pid,
                start_ticks: 1,
            },
            parent_pid: 0,
            name: name.into(),
            state: 'S',
            real_uid: Some(0),
            resident_bytes: rss,
            age_seconds: Some(1.0),
            cpu_ticks: 0,
            observed_at: at,
        }
    }

    #[test]
    fn sorts_memory_and_distinguishes_zero_from_unavailable() {
        let at = Instant::now();
        let current = ProcessSnapshot {
            processes: BTreeMap::from([
                (1, process(1, "missing", None, at)),
                (2, process(2, "zero", Some(0), at)),
                (3, process(3, "large", Some(100), at)),
            ]),
            ticks_per_second: 100,
            skipped: 1,
        };
        let old = ProcessSnapshot {
            processes: BTreeMap::new(),
            ticks_per_second: 100,
            skipped: 0,
        };
        let mut out = Vec::new();
        write_list(&mut out, &old, &current, Sort::Memory, None).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.find("large").unwrap() < text.find("zero").unwrap());
        assert!(text.find("zero").unwrap() < text.find("missing").unwrap());
        assert!(text.contains("2 0 0 S Unavailable 0"));
    }

    #[test]
    fn search_and_terminal_sanitization() {
        let at = Instant::now();
        let p = process(42, "Foo\x1b\n", Some(10), at);
        assert!(matches(&p, "foo"));
        assert!(matches(&p, "42"));
        assert!(!matches(&p, "4"));
        let snapshot = ProcessSnapshot {
            processes: BTreeMap::from([(42, p)]),
            ticks_per_second: 100,
            skipped: 0,
        };
        let mut out = Vec::new();
        write_tree(&mut out, &snapshot).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Foo\u{fffd}\u{fffd}"));
        assert!(!text.contains('\x1b'));
    }

    #[test]
    fn cpu_sort_handles_new_process_and_multicore() {
        let at = Instant::now();
        let a = process(1, "slow", Some(1), at);
        let b = process(2, "fast", Some(1), at);
        let old = ProcessSnapshot {
            processes: BTreeMap::from([(1, a.clone()), (2, b.clone())]),
            ticks_per_second: 100,
            skipped: 0,
        };
        let mut a = a;
        let mut b = b;
        a.observed_at += Duration::from_secs(1);
        b.observed_at += Duration::from_secs(1);
        b.cpu_ticks = 200;
        let current = ProcessSnapshot {
            processes: BTreeMap::from([(1, a), (2, b), (3, process(3, "new", None, at))]),
            ticks_per_second: 100,
            skipped: 0,
        };
        let mut out = Vec::new();
        write_list(&mut out, &old, &current, Sort::Cpu, None).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("2 0 0 S 200.00"));
        assert!(text.find("fast").unwrap() < text.find("slow").unwrap());
        assert!(text.find("slow").unwrap() < text.find("new").unwrap());
    }
}
