//! Native desktop entry point. Headless arguments never initialize graphics.
#![forbid(unsafe_code)]

mod brand;
mod dashboard;
mod localize;
mod widgets;

use copperlid_collectors::NativeCollector;
use copperlid_engine::{Config, Engine};
use copperlid_presentation::locale::Language;
use eframe::egui;
use localize::tr;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (language, args) = match args.as_slice() {
        [flag, code, rest @ ..] if flag == "--lang" => {
            let Some(language) = code.to_str().and_then(Language::parse) else {
                eprintln!("copperlid-gui: invalid language; use en, pt-BR or es");
                return ExitCode::from(2);
            };
            (language, rest)
        }
        _ => (Language::English, args.as_slice()),
    };
    localize::with_language(language, || run(language, args))
}

fn run(language: Language, args: &[std::ffi::OsString]) -> ExitCode {
    match args {
        [arg] if arg == "--help" || arg == "-h" => {
            println!(
                "{}",
                tr(
                    "Copperlid desktop — Understand your machine.\n\nUsage: copperlid-gui [--lang en|pt-BR|es] [--help | --version]\nNative collection: Linux. Close the window to exit.",
                    "Copperlid desktop — Entenda sua máquina.\n\nUso: copperlid-gui [--lang en|pt-BR|es] [--help | --version]\nColeta nativa: Linux. Feche a janela para sair.",
                    "Copperlid desktop — Comprende tu equipo.\n\nUso: copperlid-gui [--lang en|pt-BR|es] [--help | --version]\nRecopilación nativa: Linux. Cierra la ventana para salir.",
                )
            );
            return ExitCode::SUCCESS;
        }
        [arg] if arg == "--version" || arg == "-V" => {
            println!("copperlid-gui {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        [] => {}
        _ => {
            eprintln!(
                "copperlid-gui: {}",
                tr(
                    "invalid arguments; use --help",
                    "argumentos inválidos; use --help",
                    "argumentos no válidos; usa --help"
                )
            );
            return ExitCode::from(2);
        }
    }
    if !cfg!(target_os = "linux") {
        eprintln!(
            "copperlid-gui: {}",
            tr(
                "native collection is currently supported only on Linux",
                "coleta nativa disponível apenas no Linux",
                "recopilación nativa disponible solo en Linux"
            )
        );
        return ExitCode::FAILURE;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(brand::window_icon())
            .with_inner_size([1320.0, 880.0])
            .with_min_inner_size([760.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Copperlid",
        options,
        Box::new(move |cc| {
            widgets::apply_theme(&cc.egui_ctx, true);
            let engine = Engine::start(NativeCollector, Config::default())?;
            Ok(Box::new(dashboard::Desktop::new(engine, language)))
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
