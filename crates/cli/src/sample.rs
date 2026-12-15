//! Finite CLI consumer of the shared sampling engine.

use copperlid_core::{
    metrics::MetricsCollector,
    processes::{ProcessCollector, ProcessSnapshot},
};
use copperlid_engine::{Config, Engine};
use copperlid_presentation::{json_view, process_view, sample::write_sample};
use copperlid_presentation::{locale::tr, localized_writeln as lw};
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
                    tr(
                        "no sample received before timeout or completion",
                        "nenhuma amostra recebida antes do limite de tempo ou conclusão",
                        "no se recibió muestra antes del tiempo límite o finalización",
                    ),
                )
            })?;
        if frame.sequence != index as u64 {
            return Err(io::Error::other(tr(
                "sample consumer fell behind; a frame was skipped",
                "consumidor atrasado; uma amostra foi ignorada",
                "consumidor retrasado; se omitió una muestra",
            )));
        }
        if json {
            json_view::write_json_line(out, &frame)?;
        } else {
            if index == 1 {
                writeln!(
                    out,
                    "{}",
                    tr(
                        "Copperlid — System resource sampling",
                        "Copperlid — Amostragem de recursos do sistema",
                        "Copperlid — Muestreo de recursos del sistema"
                    )
                )?;
                lw!(
                    out,
                    "Read-only | Local | Offline | {count} interval(s), nominally 1 s each",
                    "Somente leitura | Local | Offline | {count} intervalo(s), nominalmente 1 s cada",
                    "Solo lectura | Local | Sin conexión | {count} intervalo(s), nominalmente 1 s cada",
                    count = count
                )?;
                writeln!(
                    out,
                    "{}",
                    tr(
                        "CPU: non-idle time, excluding iowait and including steal.",
                        "CPU: tempo não ocioso, excluindo espera de E/S e incluindo steal.",
                        "CPU: tiempo no inactivo, excluyendo espera de E/S e incluyendo steal."
                    )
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
                lw!(
                    out,
                    "Metrics source error: {kind:?}",
                    "Erro na fonte de métricas: {kind:?}",
                    "Error en la fuente de métricas: {kind:?}",
                    kind = kind
                )?;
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
                    lw!(
                        out,
                        "Processes: Unavailable ({:?})",
                        "Processos: Indisponíveis ({:?})",
                        "Procesos: No disponibles ({:?})",
                        frame.current.processes_error
                    )?;
                }
            }
        }
        out.flush()?;
    }
    engine.stop()
}
