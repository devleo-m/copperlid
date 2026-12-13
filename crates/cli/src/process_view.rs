//! Explicit finite process commands.
use copperlid_core::processes::ProcessCollector;
pub(super) use copperlid_presentation::process_view::Sort;
use copperlid_presentation::process_view::{write_list, write_tree};
use std::{
    io::{self, Write},
    thread,
    time::Duration,
};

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

pub(super) fn tree(collector: &impl ProcessCollector, out: &mut impl Write) -> io::Result<()> {
    write_tree(out, &collector.collect_processes()?)
}
