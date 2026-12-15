//! Finite explicit export using the shared sampling engine.

use copperlid_core::{metrics::MetricsCollector, processes::ProcessCollector};
use copperlid_engine::{Config, Engine};
use copperlid_presentation::export::{self, Format};
use std::{
    io::{self, Write},
    time::Duration,
};

pub fn run(
    collector: impl MetricsCollector + ProcessCollector + Send + 'static,
    count: usize,
    format: Format,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut engine = Engine::start(
        collector,
        Config {
            include_processes: true,
            max_samples: Some(count),
            ..Config::default()
        },
    )?;
    for index in 1..=count {
        let frame = engine
            .wait_after((index - 1) as u64, Duration::from_secs(30))?
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "no export sample received"))?;
        if frame.sequence != index as u64 {
            return Err(io::Error::other(
                "export consumer fell behind; a frame was skipped",
            ));
        }
        if index == 1 {
            export::write_header(out, format)?;
        }
        export::write_record(out, format, &frame)?;
        out.flush()?;
    }
    engine.stop()
}
