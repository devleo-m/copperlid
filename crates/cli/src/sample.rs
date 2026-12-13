//! Finite CLI consumer of the shared sampling engine.

use copperlid_core::{
    metrics::MetricsCollector,
    processes::{ProcessCollector, ProcessSnapshot},
};
use copperlid_engine::{Config, Engine};
use copperlid_presentation::{json_view, process_view, sample::write_sample};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    time::Duration,
};

pub(super) fn run(
    collector: impl MetricsCollector + ProcessCollector + Send + 'static,
    count: usize,
    include_processes: bool,
    json: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut engine = Engine::start(
        collector,
        Config {
            max_samples: Some(count),
            include_processes,
            ..Config::default()
        },
    )?;
    // Wait for the first frame before printing: unsupported platforms fail without a misleading header.
    for index in 1..=count {
        let frame = engine
            .wait_after((index - 1) as u64, Duration::from_secs(30))?
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no sample received before timeout or completion",
                )
            })?;
        if frame.sequence != index as u64 {
            return Err(io::Error::other(
                "sample consumer fell behind; a frame was skipped",
            ));
        }
        if json {
            json_view::write_json_line(out, &frame)?;
        } else {
            if index == 1 {
                writeln!(out, "Copperlid — System resource sampling")?;
                writeln!(
                    out,
                    "Read-only | Local | Offline | {count} interval(s), nominally 1 s each"
                )?;
                writeln!(
                    out,
                    "CPU: non-idle time, excluding iowait and including steal."
                )?;
            }
            write_sample(
                out,
                index,
                count,
                frame.elapsed,
                &frame.previous.metrics,
                &frame.current.metrics,
            )?;
            if let Some(kind) = frame.current.metrics_error {
                writeln!(out, "Metrics source error: {kind:?}")?;
            }
            if include_processes {
                if let Some(current) = &frame.current.processes {
                    let empty = ProcessSnapshot {
                        processes: BTreeMap::new(),
                        ticks_per_second: current.ticks_per_second,
                        skipped: 0,
                    };
                    let previous = frame.previous.processes.as_ref().unwrap_or(&empty);
                    process_view::write_list(
                        out,
                        previous,
                        current,
                        process_view::Sort::Cpu,
                        None,
                    )?;
                } else {
                    writeln!(
                        out,
                        "Processes: Unavailable ({:?})",
                        frame.current.processes_error
                    )?;
                }
            }
        }
        out.flush()?;
    }
    engine.stop()
}
