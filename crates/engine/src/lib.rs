//! Bounded, in-process sampling worker. No OS-specific or UI dependencies.
#![forbid(unsafe_code)]

use copperlid_core::{
    metrics::{CapacityUsage, MetricsCollector, MetricsSnapshot},
    processes::{ProcessCollector, ProcessSnapshot},
};
use std::{
    collections::VecDeque,
    io,
    panic::{self, AssertUnwindSafe},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const HISTORY_LIMIT: usize = 120;

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub interval: Duration,
    pub history_capacity: usize,
    pub include_processes: bool,
    /// None runs until stopped; Some(n) publishes exactly n intervals.
    pub max_samples: Option<usize>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(1),
            history_capacity: HISTORY_LIMIT,
            include_processes: true,
            max_samples: None,
        }
    }
}

impl Config {
    fn validate(self) -> io::Result<()> {
        if !(Duration::from_millis(10)..=Duration::from_secs(60)).contains(&self.interval)
            || !(1..=HISTORY_LIMIT).contains(&self.history_capacity)
            || self.max_samples == Some(0)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid engine interval, history capacity or sample count",
            ));
        }
        Ok(())
    }
}

/// A fresh observation; a source-level failure never carries stale data forward.
#[derive(Debug)]
pub struct Observation {
    pub at: Instant,
    pub metrics: MetricsSnapshot,
    pub metrics_error: Option<io::ErrorKind>,
    pub processes: Option<ProcessSnapshot>,
    pub processes_error: Option<io::ErrorKind>,
}

#[derive(Debug)]
pub struct Frame {
    pub sequence: u64,
    pub elapsed: Duration,
    pub since_start: Duration,
    pub previous: Arc<Observation>,
    pub current: Arc<Observation>,
    pub processes_requested: bool,
}

impl Frame {
    pub fn cpu_percent(&self) -> Option<f64> {
        if self.elapsed.is_zero() {
            return None;
        }
        self.current
            .metrics
            .cpu
            .as_ref()?
            .total_utilization_since(self.previous.metrics.cpu.as_ref()?)
    }
}

/// Only small global summaries are retained in history; no process lists.
#[derive(Debug, Clone, Copy)]
pub struct HistoryPoint {
    pub sequence: u64,
    pub since_start: Duration,
    pub cpu_percent: Option<f64>,
    pub ram_percent: Option<f64>,
    pub swap_percent: Option<f64>,
}

impl From<&Frame> for HistoryPoint {
    fn from(frame: &Frame) -> Self {
        let memory = frame.current.metrics.memory.unwrap_or_default();
        Self {
            sequence: frame.sequence,
            since_start: frame.since_start,
            cpu_percent: frame.cpu_percent(),
            ram_percent: CapacityUsage::from_total_available(
                memory.total_bytes,
                memory.available_bytes,
            )
            .percent,
            swap_percent: CapacityUsage::from_total_available(
                memory.swap_total_bytes,
                memory.swap_free_bytes,
            )
            .percent,
        }
    }
}

#[derive(Default)]
struct State {
    stop: bool,
    finished: bool,
    failure: Option<(io::ErrorKind, String)>,
    latest: Option<Arc<Frame>>,
    history: VecDeque<HistoryPoint>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> io::Result<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| io::Error::other("engine state poisoned"))
    }
}

/// Owns one worker. Readers only briefly lock publication state, never native I/O.
pub struct Engine {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start<C: MetricsCollector + ProcessCollector + Send + 'static>(
        collector: C,
        config: Config,
    ) -> io::Result<Self> {
        config.validate()?;
        let shared = Arc::new(Shared::default());
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("copperlid-sampler".into())
            .spawn(move || {
                let result = panic::catch_unwind(AssertUnwindSafe(|| {
                    sample_loop(&collector, config, &worker_shared)
                }))
                .unwrap_or_else(|_| Err(io::Error::other("sampling worker panicked")));
                let mut state = worker_shared
                    .state
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                state.finished = true;
                state.failure = result.err().map(|error| (error.kind(), error.to_string()));
                worker_shared.changed.notify_all();
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }

    /// Nonblocking with respect to collection; callers may hold old immutable frames.
    pub fn latest(&self) -> io::Result<Option<Arc<Frame>>> {
        Ok(self.shared.lock()?.latest.clone())
    }

    pub fn history(&self) -> io::Result<Vec<HistoryPoint>> {
        Ok(self.shared.lock()?.history.iter().copied().collect())
    }

    pub fn is_finished(&self) -> io::Result<bool> {
        Ok(self.shared.lock()?.finished)
    }

    /// Returns the newest frame after sequence, not an unbounded delivery queue.
    /// None means timeout or normal completion. Sequence gaps are observable.
    pub fn wait_after(&self, sequence: u64, timeout: Duration) -> io::Result<Option<Arc<Frame>>> {
        let state = self.shared.lock()?;
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, timeout, |s| {
                !s.finished && !s.stop && s.latest.as_ref().is_none_or(|f| f.sequence <= sequence)
            })
            .map_err(|_| io::Error::other("engine state poisoned"))?;
        if let Some(frame) = state.latest.as_ref().filter(|f| f.sequence > sequence) {
            return Ok(Some(Arc::clone(frame)));
        }
        if let Some((kind, message)) = &state.failure {
            return Err(io::Error::new(*kind, message.clone()));
        }
        Ok(None)
    }

    /// Wakes the interval wait. An in-progress native collection must return itself.
    pub fn request_stop(&self) {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.stop = true;
        self.shared.changed.notify_all();
    }

    pub fn stop(&mut self) -> io::Result<()> {
        self.request_stop();
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| io::Error::other("sampling worker join failed"))?;
        }
        let state = self.shared.lock()?;
        if let Some((kind, message)) = &state.failure {
            return Err(io::Error::new(*kind, message.clone()));
        }
        Ok(())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn observe<C: MetricsCollector + ProcessCollector>(
    collector: &C,
    include_processes: bool,
) -> io::Result<Observation> {
    let at = Instant::now();
    let (metrics, metrics_error) = match collector.collect_metrics() {
        Ok(metrics) => (metrics, None),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => return Err(error),
        Err(error) => (MetricsSnapshot::default(), Some(error.kind())),
    };
    let (processes, processes_error) = if include_processes {
        match collector.collect_processes() {
            Ok(processes) => (Some(processes), None),
            Err(error) => (None, Some(error.kind())),
        }
    } else {
        (None, None)
    };
    Ok(Observation {
        at,
        metrics,
        metrics_error,
        processes,
        processes_error,
    })
}

fn sample_loop<C: MetricsCollector + ProcessCollector>(
    collector: &C,
    config: Config,
    shared: &Shared,
) -> io::Result<()> {
    if shared.lock()?.stop {
        return Ok(());
    }
    let mut previous = Arc::new(observe(collector, config.include_processes)?);
    let start = previous.at;
    let mut sequence = 0u64;
    let mut count = 0usize;
    loop {
        // No catch-up bursts: sleep only the remaining interval, or collect once if late.
        let remaining = config.interval.saturating_sub(previous.at.elapsed());
        let state = shared.lock()?;
        let (state, _) = shared
            .changed
            .wait_timeout_while(state, remaining, |s| !s.stop)
            .map_err(|_| io::Error::other("engine state poisoned"))?;
        if state.stop {
            return Ok(());
        }
        drop(state);
        let current = Arc::new(observe(collector, config.include_processes)?);
        sequence = sequence
            .checked_add(1)
            .ok_or_else(|| io::Error::other("sample sequence exhausted"))?;
        let frame = Arc::new(Frame {
            sequence,
            elapsed: current.at.saturating_duration_since(previous.at),
            since_start: current.at.saturating_duration_since(start),
            previous,
            current: Arc::clone(&current),
            processes_requested: config.include_processes,
        });
        let point = HistoryPoint::from(frame.as_ref());
        let mut state = shared.lock()?;
        if state.stop {
            return Ok(());
        }
        if state.history.len() == config.history_capacity {
            state.history.pop_front();
        }
        state.history.push_back(point);
        state.latest = Some(frame);
        shared.changed.notify_all();
        drop(state);
        previous = current;
        if let Some(limit) = config.max_samples {
            count += 1;
            if count == limit {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::{
        MemoryInfo,
        metrics::{CpuCounters, CpuTimes},
    };
    use std::{cell::Cell, collections::BTreeMap};

    #[derive(Default)]
    struct Fixture {
        calls: Cell<u64>,
        fail_at: Option<u64>,
        unsupported: bool,
    }

    impl MetricsCollector for Fixture {
        fn collect_metrics(&self) -> io::Result<MetricsSnapshot> {
            let n = self.calls.get();
            self.calls.set(n + 1);
            if self.unsupported {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "fixture unsupported",
                ));
            }
            if self.fail_at == Some(n) {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "fixture"));
            }
            let counters = CpuCounters([n * 5, 0, 0, n * 5, 0, 0, 0, 0]);
            Ok(MetricsSnapshot {
                cpu: Some(CpuTimes {
                    total: counters,
                    logical: BTreeMap::from([(0, counters)]),
                }),
                memory: Some(MemoryInfo {
                    total_bytes: Some(100),
                    available_bytes: Some(25),
                    ..MemoryInfo::default()
                }),
                ..MetricsSnapshot::default()
            })
        }
    }

    impl ProcessCollector for Fixture {
        fn collect_processes(&self) -> io::Result<ProcessSnapshot> {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "fixture process error",
            ))
        }
    }

    fn config(count: usize) -> Config {
        Config {
            interval: Duration::from_millis(10),
            history_capacity: 2,
            max_samples: Some(count),
            ..Config::default()
        }
    }

    fn finish(engine: &Engine, last: u64) -> Arc<Frame> {
        let mut sequence = 0;
        loop {
            let frame = engine
                .wait_after(sequence, Duration::from_secs(5))
                .unwrap()
                .expect("sample before timeout");
            sequence = frame.sequence;
            if sequence == last {
                return frame;
            }
        }
    }

    #[test]
    fn bounded_history_and_partial_process_error() {
        let mut engine = Engine::start(Fixture::default(), config(4)).unwrap();
        let frame = finish(&engine, 4);
        assert_eq!(frame.cpu_percent(), Some(50.0));
        assert_eq!(
            frame.current.processes_error,
            Some(io::ErrorKind::PermissionDenied)
        );
        assert_eq!(
            engine
                .history()
                .unwrap()
                .iter()
                .map(|p| p.sequence)
                .collect::<Vec<_>>(),
            vec![3, 4]
        );
        assert_eq!(engine.history().unwrap()[1].ram_percent, Some(75.0));
        engine.stop().unwrap();
        assert!(engine.is_finished().unwrap());
    }

    #[test]
    fn failure_breaks_baseline_and_then_recovers() {
        let mut engine = Engine::start(
            Fixture {
                fail_at: Some(1),
                ..Fixture::default()
            },
            Config {
                history_capacity: 4,
                ..config(3)
            },
        )
        .unwrap();
        finish(&engine, 3);
        assert_eq!(
            engine
                .history()
                .unwrap()
                .iter()
                .map(|p| p.cpu_percent)
                .collect::<Vec<_>>(),
            vec![None, None, Some(50.0)]
        );
        engine.stop().unwrap();
    }

    #[test]
    fn rejects_invalid_config_and_reports_unsupported() {
        assert!(Engine::start(Fixture::default(), config(0)).is_err());
        assert!(
            Engine::start(
                Fixture::default(),
                Config {
                    history_capacity: 121,
                    ..config(1)
                }
            )
            .is_err()
        );
        let engine = Engine::start(
            Fixture {
                unsupported: true,
                ..Fixture::default()
            },
            config(1),
        )
        .unwrap();
        let error = engine.wait_after(0, Duration::from_secs(5)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    }

    #[test]
    fn stop_wakes_long_interval_and_disabled_processes_are_absent() {
        let mut engine = Engine::start(
            Fixture::default(),
            Config {
                interval: Duration::from_secs(60),
                include_processes: false,
                ..Config::default()
            },
        )
        .unwrap();
        engine.stop().unwrap();
        assert!(engine.is_finished().unwrap());
        assert!(engine.latest().unwrap().is_none());
        let mut engine = Engine::start(
            Fixture::default(),
            Config {
                include_processes: false,
                ..config(1)
            },
        )
        .unwrap();
        let frame = finish(&engine, 1);
        assert!(!frame.processes_requested);
        assert!(frame.current.processes_error.is_none());
        engine.stop().unwrap();
    }

    #[test]
    fn held_frame_is_not_changed_by_later_publication() {
        let mut engine = Engine::start(Fixture::default(), config(3)).unwrap();
        let first = engine
            .wait_after(0, Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let seq = first.sequence;
        let last = finish(&engine, 3);
        assert_eq!(first.sequence, seq);
        assert_eq!(last.sequence, 3);
        engine.stop().unwrap();
    }
}
