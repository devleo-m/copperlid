//! Minimal terminal entry point. All native collection lives in the collectors crate.

#![forbid(unsafe_code)]

mod export;
mod io_view;
mod process_view;
mod sample;
mod tui;

use copperlid_collectors::NativeCollector;
use copperlid_core::{SystemCollector, SystemInfo, processes::ProcessCollector};
use copperlid_core::{io_metrics::VolumeCollector, metrics::MetricsCollector};
use copperlid_presentation::{export::Format, locale::Language};
use copperlid_presentation::{format_bytes, safe_text};
use std::io::{self, Write};
use std::{env, ffi::OsStr, process::ExitCode};

const HELP: &str = "Copperlid — Understand your machine.\n\nUsage: copperlid [COMMAND]\n\nCommands:\n  info       Show local system information (Linux)\n  sample [N] Sample CPU, memory, disk and network N times (1-60; default 1; Linux)\n  monitor [N] [--json]  Sample system and processes; JSON Lines optional (Linux)\n  volumes    Show selected local filesystem capacities (Linux)\n  processes [cpu|memory|pid] [QUERY]  Show up to 30 processes (Linux)\n  tree       Show process parent tree (Linux)\n  tui        Open interactive terminal dashboard (Linux)\n  export json|csv [N]  Export a privacy-minimized summary (1-60; Linux)\n  guide [en|pt-BR|es]  Explain metrics and privacy (all platforms)\n  --help     Show this help\n  --version  Show the application version";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Info,
    Sample(usize),
    Monitor(usize, bool),
    Export(Format, usize),
    Guide(Language),
    Volumes,
    Processes(process_view::Sort, Option<String>),
    Tree,
    Tui,
}

fn parse_command(args: &[std::ffi::OsString]) -> Result<Command, &'static str> {
    match args {
        [] => Ok(Command::Help),
        [arg] if arg == OsStr::new("--help") || arg == OsStr::new("-h") => Ok(Command::Help),
        [arg] if arg == OsStr::new("--version") || arg == OsStr::new("-V") => Ok(Command::Version),
        [arg] if arg == OsStr::new("guide") => Ok(Command::Guide(Language::default())),
        [arg, language] if arg == OsStr::new("guide") => language
            .to_str()
            .and_then(Language::parse)
            .map(Command::Guide)
            .ok_or("invalid language; use en, pt-BR or es"),
        [arg, format] if arg == OsStr::new("export") => parse_export(format, None),
        [arg, format, count] if arg == OsStr::new("export") => parse_export(format, Some(count)),
        [arg] if arg == OsStr::new("info") => Ok(Command::Info),
        [arg] if arg == OsStr::new("volumes") => Ok(Command::Volumes),
        [arg] if arg == OsStr::new("tui") => Ok(Command::Tui),
        [arg] if arg == OsStr::new("tree") => Ok(Command::Tree),
        [arg] if arg == OsStr::new("processes") => {
            Ok(Command::Processes(process_view::Sort::Cpu, None))
        }
        [arg, sort] if arg == OsStr::new("processes") => sort
            .to_str()
            .and_then(process_view::Sort::parse)
            .map(|sort| Command::Processes(sort, None))
            .ok_or("invalid process sort; use --help"),
        [arg, sort, query] if arg == OsStr::new("processes") => {
            let sort = sort
                .to_str()
                .and_then(process_view::Sort::parse)
                .ok_or("invalid process sort; use --help")?;
            let query = query
                .to_str()
                .filter(|q| !q.is_empty())
                .ok_or("invalid process query; use --help")?;
            Ok(Command::Processes(sort, Some(query.to_owned())))
        }
        [arg] if arg == OsStr::new("monitor") => Ok(Command::Monitor(1, false)),
        [arg, flag] if arg == OsStr::new("monitor") && flag == OsStr::new("--json") => {
            Ok(Command::Monitor(1, true))
        }
        [arg, count] if arg == OsStr::new("monitor") => parse_monitor_count(count, false),
        [arg, count, flag] if arg == OsStr::new("monitor") && flag == OsStr::new("--json") => {
            parse_monitor_count(count, true)
        }
        [arg] if arg == OsStr::new("sample") => Ok(Command::Sample(1)),
        [arg, count] if arg == OsStr::new("sample") => count
            .to_str()
            .and_then(|count| count.parse::<usize>().ok())
            .filter(|count| (1..=60).contains(count))
            .map(Command::Sample)
            .ok_or("sample count must be between 1 and 60; use --help"),
        _ => Err("unknown command or extra arguments; use --help"),
    }
}

fn parse_export(format: &OsStr, count: Option<&OsStr>) -> Result<Command, &'static str> {
    let format = format
        .to_str()
        .and_then(Format::parse)
        .ok_or("invalid export format; use json or csv")?;
    let count = match count {
        None => 1,
        Some(value) => value
            .to_str()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| (1..=60).contains(n))
            .ok_or("export count must be between 1 and 60")?,
    };
    Ok(Command::Export(format, count))
}

fn parse_monitor_count(count: &OsStr, json: bool) -> Result<Command, &'static str> {
    count
        .to_str()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| (1..=60).contains(count))
        .map(|count| Command::Monitor(count, json))
        .ok_or("monitor count must be between 1 and 60; use --help")
}

fn format_number(value: Option<usize>) -> String {
    value.map_or_else(|| "Unavailable".into(), |value| value.to_string())
}

fn format_flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "yes",
        Some(false) => "no",
        None => "Unavailable",
    }
}

fn format_cache(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.2} MiB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{:.2} KiB", bytes as f64 / 1024.0)
    }
}

fn write_info(out: &mut impl Write, info: &SystemInfo) -> io::Result<()> {
    writeln!(out, "Copperlid — Understand your machine.")?;
    writeln!(out, "\nSYSTEM")?;
    writeln!(out, "Operating system:       {}", safe_text(Some(&info.os)))?;
    writeln!(
        out,
        "Architecture:           {}",
        safe_text(Some(&info.architecture))
    )?;
    writeln!(
        out,
        "Distribution:           {}",
        safe_text(info.distribution.as_deref())
    )?;
    writeln!(
        out,
        "Kernel release:         {}",
        safe_text(info.kernel_release.as_deref())
    )?;

    writeln!(out, "\nCPU")?;
    writeln!(
        out,
        "Vendor:                 {}",
        safe_text(info.cpu.vendor.as_deref())
    )?;
    writeln!(
        out,
        "Model:                  {}",
        safe_text(info.cpu.model.as_deref())
    )?;
    writeln!(
        out,
        "Logical CPUs (reported): {}",
        format_number(info.cpu.logical_cpus)
    )?;
    writeln!(
        out,
        "Physical cores (reported): {}",
        format_number(info.cpu.physical_cores)
    )?;
    writeln!(
        out,
        "CPU packages (reported): {}",
        format_number(info.cpu.packages)
    )?;
    writeln!(
        out,
        "Available parallelism:  {}",
        format_number(info.available_parallelism)
    )?;
    let frequency = info.cpu.max_frequency_khz.map_or_else(
        || "Unavailable".into(),
        |khz| format!("{:.2} GHz ({khz} kHz)", khz as f64 / 1_000_000.0),
    );
    writeln!(out, "Reported maximum clock: {frequency}")?;
    match &info.cpu.caches {
        Some(caches) => {
            for cache in caches {
                writeln!(
                    out,
                    "L{} {} cache: {} ({} instances)",
                    cache.level,
                    safe_text(Some(&cache.kind)),
                    format_cache(cache.total_bytes),
                    cache.instances
                )?;
            }
        }
        None => writeln!(out, "CPU caches:             Unavailable")?,
    }

    writeln!(out, "\nMEMORY")?;
    writeln!(
        out,
        "Total physical memory:  {}",
        format_bytes(info.memory.total_bytes)
    )?;
    writeln!(
        out,
        "Available memory:       {}",
        format_bytes(info.memory.available_bytes)
    )?;
    writeln!(
        out,
        "Total swap:             {}",
        format_bytes(info.memory.swap_total_bytes)
    )?;
    writeln!(
        out,
        "Free swap:              {}",
        format_bytes(info.memory.swap_free_bytes)
    )?;

    writeln!(out, "\nBLOCK DEVICES (capacity, not filesystem usage)")?;
    match &info.block_devices {
        None => writeln!(out, "Unavailable")?,
        Some(devices) if devices.is_empty() => writeln!(out, "No matching devices")?,
        Some(devices) => {
            for device in devices {
                writeln!(
                    out,
                    "{}: {} | rotational: {} | removable: {}",
                    safe_text(Some(&device.name)),
                    format_bytes(device.size_bytes),
                    format_flag(device.rotational),
                    format_flag(device.removable)
                )?;
            }
        }
    }
    writeln!(out, "\nRead-only | Local | Offline")
}

fn run(
    command: Command,
    collector: &impl SystemCollector,
    metrics: impl MetricsCollector + VolumeCollector + ProcessCollector + Send + 'static,
    out: &mut impl Write,
) -> io::Result<()> {
    match command {
        Command::Help => writeln!(out, "{HELP}"),
        Command::Version => writeln!(out, "copperlid {}", env!("CARGO_PKG_VERSION")),
        Command::Guide(language) => write!(out, "{}", language.guide()),
        Command::Export(format, count) => export::run(metrics, count, format, out),
        Command::Info => write_info(out, &collector.collect()?),
        Command::Sample(count) => sample::run(metrics, count, false, false, out),
        Command::Monitor(count, json) => sample::run(metrics, count, true, json, out),
        Command::Volumes => io_view::write_volumes(out, &metrics.collect_volumes()?),
        Command::Processes(sort, query) => process_view::run(&metrics, sort, query.as_deref(), out),
        Command::Tree => process_view::tree(&metrics, out),
        Command::Tui => Err(io::Error::other("TUI requires direct terminal access")),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let command = match parse_command(&args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("copperlid: {error}");
            return ExitCode::from(2);
        }
    };

    let result = if command == Command::Tui {
        tui::run()
    } else {
        let mut out = io::stdout().lock();
        run(command, &NativeCollector, NativeCollector, &mut out).and_then(|()| out.flush())
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("copperlid: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_collectors::FakeCollector;
    use copperlid_core::{BlockDevice, CpuInfo, MemoryInfo};

    #[test]
    fn displays_fixture_without_native_collection() {
        let collector = FakeCollector::new(SystemInfo {
            os: "fixture".into(),
            architecture: "x86_64".into(),
            distribution: Some("Fixture Linux".into()),
            kernel_release: None,
            available_parallelism: Some(4),
            cpu: CpuInfo {
                logical_cpus: Some(4),
                physical_cores: Some(2),
                ..CpuInfo::default()
            },
            memory: MemoryInfo {
                total_bytes: Some(1_073_741_824),
                available_bytes: None,
                swap_total_bytes: Some(0),
                ..MemoryInfo::default()
            },
            block_devices: Some(vec![BlockDevice {
                name: "testdisk".into(),
                size_bytes: Some(1_073_741_824),
                rotational: Some(false),
                removable: None,
            }]),
        });
        let mut output = Vec::new();
        run(Command::Info, &collector, NativeCollector, &mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("1.00 GiB (1073741824 bytes)"));
        assert!(output.contains("Unavailable"));
        assert!(output.contains("Physical cores (reported): 2"));
        assert!(output.contains("testdisk: 1.00 GiB"));
        assert!(output.contains("rotational: no | removable: Unavailable"));
        assert!(output.contains("Fixture Linux"));
    }

    #[test]
    fn sanitizes_terminal_text() {
        assert_eq!(
            safe_text(Some("test\x1b[31m\n")),
            "test\u{fffd}[31m\u{fffd}"
        );
        assert_eq!(safe_text(Some("normal")), "normal");
        assert_eq!(safe_text(None), "Unavailable");
    }

    #[test]
    fn formats_zero_as_a_real_value() {
        assert_eq!(format_bytes(Some(0)), "0.00 GiB (0 bytes)");
        assert_eq!(format_bytes(None), "Unavailable");
    }
}
