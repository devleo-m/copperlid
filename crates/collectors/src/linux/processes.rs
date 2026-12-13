//! Read process metadata from procfs without command lines or environment data.

use copperlid_core::processes::{ProcessIdentity, ProcessInfo};
use std::time::Instant;

fn parse_stat(
    input: &[u8],
    expected_pid: u32,
    observed_at: Instant,
    page_size: u64,
) -> Option<ProcessInfo> {
    // comm can contain spaces, parentheses, newlines and non-UTF-8 bytes.
    let open = input.iter().position(|&b| b == b'(')?;
    let close = input.iter().rposition(|&b| b == b')')?;
    if close <= open || input.get(close + 1) != Some(&b' ') {
        return None;
    }
    let pid = std::str::from_utf8(&input[..open])
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    if pid != expected_pid || pid == 0 {
        return None;
    }
    let fields: Vec<_> = std::str::from_utf8(&input[close + 1..])
        .ok()?
        .split_whitespace()
        .collect();
    let state = fields.first()?;
    if state.len() != 1 || !state.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    // After comm: state is field 3, PPID 4, utime 14, stime 15, starttime 22, RSS 24.
    let user = fields.get(11)?.parse::<u64>().ok()?;
    let system = fields.get(12)?.parse::<u64>().ok()?;
    let rss = fields
        .get(21)?
        .parse::<i64>()
        .ok()
        .and_then(|pages| u64::try_from(pages).ok())
        .filter(|_| page_size > 0)
        .and_then(|pages| pages.checked_mul(page_size));
    Some(ProcessInfo {
        identity: ProcessIdentity {
            pid,
            start_ticks: fields.get(19)?.parse().ok()?,
        },
        parent_pid: fields.get(1)?.parse().ok()?,
        name: String::from_utf8_lossy(&input[open + 1..close]).into_owned(),
        state: state.as_bytes()[0] as char,
        real_uid: None,
        resident_bytes: rss,
        age_seconds: None,
        cpu_ticks: user.checked_add(system)?,
        observed_at,
    })
}

fn parse_uid(input: &[u8]) -> Option<u32> {
    let mut rows = input
        .split(|&b| b == b'\n')
        .filter_map(|line| line.strip_prefix(b"Uid:"));
    let first = std::str::from_utf8(rows.next()?).ok()?;
    if rows.next().is_some() {
        return None;
    }
    let ids = first
        .split_whitespace()
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if ids.len() != 4 {
        return None;
    }
    Some(ids[0])
}

fn process_age(uptime: f64, start_ticks: u64, ticks_per_second: u64) -> Option<f64> {
    if ticks_per_second == 0 || !uptime.is_finite() {
        return None;
    }
    let age = uptime - start_ticks as f64 / ticks_per_second as f64;
    (age >= 0.0).then_some(age)
}

#[cfg(target_os = "linux")]
pub(crate) fn collect() -> std::io::Result<copperlid_core::processes::ProcessSnapshot> {
    use copperlid_core::processes::ProcessSnapshot;
    use std::{collections::BTreeMap, fs};
    let ticks_per_second = rustix::param::clock_ticks_per_second();
    let page_size = rustix::param::page_size() as u64;
    let uptime = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok());
    let mut processes = BTreeMap::new();
    let mut skipped = 0usize;
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == 0 {
            continue;
        }
        let path = entry.path();
        let read = || {
            let at = Instant::now();
            parse_stat(&fs::read(path.join("stat")).ok()?, pid, at, page_size)
        };
        let Some(first) = read() else {
            skipped += 1;
            continue;
        };
        let uid = fs::read(path.join("status"))
            .ok()
            .and_then(|text| parse_uid(&text));
        // Recheck identity after status: do not attach metadata from a reused PID.
        let Some(mut current) = read().filter(|p| p.identity == first.identity) else {
            skipped += 1;
            continue;
        };
        current.real_uid = uid;
        current.age_seconds = uptime
            .and_then(|value| process_age(value, current.identity.start_ticks, ticks_per_second));
        processes.insert(pid, current);
    }
    Ok(ProcessSnapshot {
        processes,
        ticks_per_second,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &[u8], user: &str, rss: &str) -> Vec<u8> {
        let mut input = b"42 (".to_vec();
        input.extend_from_slice(name);
        input.extend_from_slice(
            format!(") S 1 0 0 0 0 0 0 0 0 0 {user} 20 0 0 0 0 0 0 123 4096 {rss}\n").as_bytes(),
        );
        input
    }

    #[test]
    fn parses_names_with_parentheses_and_arbitrary_bytes() {
        let value = parse_stat(
            &fixture(b"a) b(\n\xff", "10", "3"),
            42,
            Instant::now(),
            4096,
        )
        .unwrap();
        assert_eq!(
            value.identity,
            ProcessIdentity {
                pid: 42,
                start_ticks: 123
            }
        );
        assert_eq!(value.name, "a) b(\n\u{fffd}");
        assert_eq!(value.parent_pid, 1);
        assert_eq!(value.state, 'S');
        assert_eq!(value.cpu_ticks, 30);
        assert_eq!(value.resident_bytes, Some(12288));
    }

    #[test]
    fn rejects_truncated_mismatched_and_overflowing_cpu_rows() {
        let at = Instant::now();
        assert!(parse_stat(b"42 (bad) S 1", 42, at, 4096).is_none());
        assert!(parse_stat(&fixture(b"ok", "10", "1"), 43, at, 4096).is_none());
        assert!(parse_stat(&fixture(b"ok", "18446744073709551615", "1"), 42, at, 4096).is_none());
    }

    #[test]
    fn rss_is_optional_and_zero_is_valid() {
        for (rss, expected) in [("-1", None), ("9223372036854775807", None), ("0", Some(0))] {
            assert_eq!(
                parse_stat(&fixture(b"ok", "1", rss), 42, Instant::now(), 4096)
                    .unwrap()
                    .resident_bytes,
                expected
            );
        }
    }

    #[test]
    fn real_uid_is_not_effective_uid() {
        assert_eq!(parse_uid(b"Name:\tfoo\nUid:\t1000\t0\t0\t0\n"), Some(1000));
        assert_eq!(parse_uid(b"Uid: 0 0 0 0\n"), Some(0));
        assert_eq!(parse_uid(b"Uid: 1 2\n"), None);
        assert_eq!(parse_uid(b"Uid: 1 2 3 4\nUid: 1 2 3 4\n"), None);
    }

    #[test]
    fn computes_age_without_guessing_missing_clock() {
        assert_eq!(process_age(10.0, 250, 100), Some(7.5));
        assert_eq!(process_age(1.0, 250, 100), None);
        assert_eq!(process_age(10.0, 250, 0), None);
        assert_eq!(process_age(f64::NAN, 250, 100), None);
    }
}
