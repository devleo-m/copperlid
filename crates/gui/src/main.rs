//! Native desktop entry point. Headless arguments never initialize graphics.
#![forbid(unsafe_code)]

mod dashboard;
mod widgets;

use copperlid_collectors::NativeCollector;
use copperlid_engine::{Config, Engine};
use eframe::egui;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [arg] if arg == "--help" || arg == "-h" => {
            println!(
                "Copperlid desktop — Understand your machine.\n\nUsage: copperlid-gui [--help | --version]\nNative collection: Linux. Close the window to exit."
            );
            return ExitCode::SUCCESS;
        }
        [arg] if arg == "--version" || arg == "-V" => {
            println!("copperlid-gui {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        [] => {}
        _ => {
            eprintln!("copperlid-gui: invalid arguments; use --help");
            return ExitCode::from(2);
        }
    }
    if !cfg!(target_os = "linux") {
        eprintln!("copperlid-gui: native collection is currently supported only on Linux");
        return ExitCode::FAILURE;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([760.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Copperlid",
        options,
        Box::new(|cc| {
            widgets::apply_theme(&cc.egui_ctx, true);
            let engine = Engine::start(NativeCollector, Config::default())?;
            Ok(Box::new(dashboard::Desktop::new(engine)))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("copperlid-gui: {error}");
            ExitCode::FAILURE
        }
    }
}
