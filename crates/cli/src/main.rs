//! Minimal terminal entry point. All native collection lives in the collectors crate.

#![forbid(unsafe_code)]

use copperlid_collectors::NativeCollector;
use copperlid_core::{SystemCollector, SystemInfo};
use std::io::{self, Write};
use std::{env, ffi::OsStr, process::ExitCode};

const HELP: &str = "Copperlid — Understand your machine.\n\nUsage: copperlid [COMMAND]\n\nCommands:\n  info       Show local system information (Linux)\n  --help     Show this help\n  --version  Show the application version";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Info,
}

fn parse_command(args: &[std::ffi::OsString]) -> Result<Command, &'static str> {
    match args {
        [] => Ok(Command::Help),
        [arg] if arg == OsStr::new("--help") || arg == OsStr::new("-h") => Ok(Command::Help),
        [arg] if arg == OsStr::new("--version") || arg == OsStr::new("-V") => Ok(Command::Version),
        [arg] if arg == OsStr::new("info") => Ok(Command::Info),
        _ => Err("unknown command or extra arguments; use --help"),
    }
}

fn format_bytes(value: Option<u64>) -> String {
    match value {
        Some(bytes) => format!("{:.2} GiB ({bytes} bytes)", bytes as f64 / 1_073_741_824.0),
        None => "Unavailable".into(),
    }
}

fn write_info(out: &mut impl Write, info: &SystemInfo) -> io::Result<()> {
    writeln!(out, "Copperlid — Understand your machine.")?;
    writeln!(out, "Operating system:       {}", info.os)?;
    writeln!(out, "Architecture:           {}", info.architecture)?;
    let parallelism = info
        .available_parallelism
        .map_or_else(|| "Unavailable".into(), |value| value.to_string());
    writeln!(out, "Available parallelism:  {parallelism}")?;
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
    writeln!(out, "Read-only | Local | Offline")
}

fn run(command: Command, collector: &impl SystemCollector, out: &mut impl Write) -> io::Result<()> {
    match command {
        Command::Help => writeln!(out, "{HELP}"),
        Command::Version => writeln!(out, "copperlid {}", env!("CARGO_PKG_VERSION")),
        Command::Info => write_info(out, &collector.collect()?),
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

    let mut out = io::stdout().lock();
    match run(command, &NativeCollector, &mut out).and_then(|()| out.flush()) {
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
    use copperlid_core::MemoryInfo;

    #[test]
    fn displays_fixture_without_native_collection() {
        let collector = FakeCollector::new(SystemInfo {
            os: "fixture".into(),
            architecture: "x86_64".into(),
            available_parallelism: Some(4),
            memory: MemoryInfo {
                total_bytes: Some(1_073_741_824),
                available_bytes: None,
            },
        });
        let mut output = Vec::new();
        run(Command::Info, &collector, &mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("1.00 GiB (1073741824 bytes)"));
        assert!(output.contains("Unavailable"));
    }

    #[test]
    fn formats_zero_as_a_real_value() {
        assert_eq!(format_bytes(Some(0)), "0.00 GiB (0 bytes)");
        assert_eq!(format_bytes(None), "Unavailable");
    }
}
