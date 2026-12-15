//! Interactive terminal consumer of the shared monitoring engine.

use copperlid_collectors::NativeCollector;
use copperlid_core::{
    metrics::CapacityUsage,
    processes::{ProcessSnapshot, tree_order},
};
use copperlid_engine::{Config, Engine, Frame as SampleFrame, HistoryPoint};
use copperlid_presentation::{
    locale::{Language, language, tr, with_language},
    localized_format as lf,
};
use copperlid_presentation::{
    process_view::{self, Sort},
    safe_text,
};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::{Backend, CrosstermBackend},
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Borders, List, ListItem, Paragraph, Tabs, Wrap},
};
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal},
    sync::Arc,
    time::Duration,
};

const GRAPHITE: Color = Color::Rgb(16, 20, 24);
const MINT: Color = Color::Rgb(101, 214, 163);
const SLATE: Color = Color::Rgb(36, 44, 52);
const WHITE: Color = Color::Rgb(233, 237, 242);
const PAGE_COUNT: usize = 7;
fn pages(short: bool) -> [&'static str; PAGE_COUNT] {
    if short {
        [
            tr("Over", "Geral", "Gral"),
            "CPU",
            "RAM",
            tr("Disk", "Disco", "Disco"),
            tr("Net", "Rede", "Red"),
            "Proc",
            tr("Tree", "Árv", "Árb"),
        ]
    } else {
        [
            tr("Overview", "Visão geral", "Vista general"),
            "CPU",
            tr("Memory", "Memória", "Memoria"),
            tr("Storage", "Discos", "Discos"),
            tr("Network", "Rede", "Red"),
            tr("Processes", "Processos", "Procesos"),
            tr("Tree", "Árvore", "Árbol"),
        ]
    }
}

struct TerminalGuard {
    active: bool,
}

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let guard = Self { active: true };
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(guard)
    }

    fn restore(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        // Attempt every operation even if another fails. Drop retries on error.
        let leave = execute!(io::stdout(), LeaveAlternateScreen);
        let show = execute!(io::stdout(), Show);
        let raw = disable_raw_mode();
        let result = leave.and(show).and(raw);
        if result.is_ok() {
            self.active = false;
        }
        result
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

struct App {
    language: Language,
    page: usize,
    selected: usize,
    query: String,
    editing: bool,
    sort: Sort,
    paused: bool,
    latest: Option<Arc<SampleFrame>>,
    history: Vec<HistoryPoint>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            language: language(),
            page: 0,
            selected: 0,
            query: String::new(),
            editing: false,
            sort: Sort::Cpu,
            paused: false,
            latest: None,
            history: Vec::new(),
        }
    }
}

impl App {
    fn key(&mut self, key: KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return false;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return true;
        }
        if self.editing {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => self.editing = false,
                KeyCode::Backspace => {
                    self.query.pop();
                    self.selected = 0;
                }
                KeyCode::Char(ch)
                    if !ch.is_control()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && self.query.chars().count() < 80 =>
                {
                    self.query.push(ch);
                    self.selected = 0;
                }
                _ => {}
            }
            return false;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Tab | KeyCode::Right => self.change_page((self.page + 1) % PAGE_COUNT),
            KeyCode::BackTab | KeyCode::Left => {
                self.change_page((self.page + PAGE_COUNT - 1) % PAGE_COUNT)
            }
            KeyCode::Char(ch @ '1'..='7') => self.change_page((ch as usize) - ('1' as usize)),
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => self.selected = self.selected.saturating_add(1),
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(10),
            KeyCode::PageDown => self.selected = self.selected.saturating_add(10),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = usize::MAX,
            KeyCode::Char('l') => {
                self.language = match self.language {
                    Language::English => Language::Portuguese,
                    Language::Portuguese => Language::Spanish,
                    Language::Spanish => Language::English,
                }
            }
            KeyCode::Char(' ') => self.paused = !self.paused,
            KeyCode::Char('/') => {
                self.change_page(5);
                self.editing = true;
            }
            KeyCode::Char('x') => {
                self.query.clear();
                self.selected = 0;
            }
            KeyCode::Char('s') if self.page == 5 => {
                self.sort = match self.sort {
                    Sort::Cpu => Sort::Memory,
                    Sort::Memory => Sort::Pid,
                    Sort::Pid => Sort::Cpu,
                };
                self.selected = 0;
            }
            _ => {}
        }
        false
    }

    fn change_page(&mut self, page: usize) {
        self.page = page;
        self.selected = 0;
        self.editing = false;
    }

    fn refresh(&mut self, engine: &Engine) -> io::Result<bool> {
        if self.paused {
            return Ok(false);
        }
        let latest = engine.latest()?;
        if latest.as_ref().map(|f| f.sequence) == self.latest.as_ref().map(|f| f.sequence) {
            return Ok(false);
        }
        self.history = engine.history()?;
        // Publication may advance between the two reads; never show future history.
        if let Some(frame) = &latest {
            self.history
                .retain(|point| point.sequence <= frame.sequence);
        }
        self.latest = latest;
        Ok(true)
    }
}

fn compact(value: Option<u64>) -> String {
    let Some(bytes) = value else {
        return tr("N/A", "N/D", "N/D").into();
    };
    for (unit, scale) in [
        ("TiB", 1u64 << 40),
        ("GiB", 1 << 30),
        ("MiB", 1 << 20),
        ("KiB", 1 << 10),
    ] {
        if bytes >= scale {
            return format!("{:.2} {unit}", bytes as f64 / scale as f64);
        }
    }
    format!("{bytes} B")
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| tr("N/A", "N/D", "N/D").into(), |v| format!("{v:.2}%"))
}

fn rate(value: Option<f64>) -> String {
    value.map_or_else(|| tr("N/A", "N/D", "N/D").into(), |v| format!("{v:.2} B/s"))
}

fn bar(value: Option<f64>) -> String {
    let Some(value) = value.filter(|v| v.is_finite()) else {
        return tr("[----------] N/A", "[----------] N/D", "[----------] N/D").into();
    };
    let n = (value.clamp(0.0, 100.0) / 10.0).round() as usize;
    format!(
        "[{}{}] {}",
        "#".repeat(n),
        "-".repeat(10 - n),
        percent(Some(value))
    )
}

fn history_line(values: impl Iterator<Item = Option<f64>>, width: usize) -> String {
    let symbols = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let values: Vec<_> = values.collect();
    values
        .iter()
        .skip(values.len().saturating_sub(width))
        .map(|value| match value.filter(|v| v.is_finite()) {
            Some(v) => symbols[(v.clamp(0.0, 100.0) * 7.0 / 100.0).round() as usize],
            None => '·',
        })
        .collect()
}

struct ViewRow {
    text: String,
    detail: String,
}

impl ViewRow {
    fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            detail: String::new(),
        }
    }
}

fn memory_rows(frame: &SampleFrame) -> Vec<ViewRow> {
    let m = frame.current.metrics.memory.unwrap_or_default();
    [
        ("RAM", m.total_bytes, m.available_bytes),
        ("Swap", m.swap_total_bytes, m.swap_free_bytes),
    ]
    .into_iter()
    .map(|(name, total, available)| {
        let used = CapacityUsage::from_total_available(total, available);
        ViewRow::new(format!(
            "{name:<5} {}  {} / {}",
            bar(used.percent),
            compact(used.used_bytes),
            compact(total)
        ))
    })
    .collect()
}

fn build_rows(app: &App, width: usize) -> Vec<ViewRow> {
    let Some(frame) = app.latest.as_deref() else {
        return vec![ViewRow::new(tr(
            "Waiting for the first measured interval...",
            "Aguardando o primeiro intervalo medido...",
            "Esperando el primer intervalo medido...",
        ))];
    };
    let current = &frame.current.metrics;
    let old = &frame.previous.metrics;
    match app.page {
        0 => {
            let mut rows = vec![ViewRow::new(format!("CPU   {}", bar(frame.cpu_percent())))];
            rows.extend(memory_rows(frame));
            let n = width.saturating_sub(12).min(120);
            rows.push(ViewRow::new(lf!(
                "CPU hist  {}",
                "Hist CPU  {}",
                "Hist CPU  {}",
                history_line(app.history.iter().map(|p| p.cpu_percent), n)
            )));
            rows.push(ViewRow::new(lf!(
                "RAM hist  {}",
                "Hist RAM  {}",
                "Hist RAM  {}",
                history_line(app.history.iter().map(|p| p.ram_percent), n)
            )));
            rows.push(ViewRow::new(lf!(
                "Swap hist {}",
                "Hist Swap {}",
                "Hist Swap {}",
                history_line(app.history.iter().map(|p| p.swap_percent), n)
            )));
            rows.push(ViewRow::new(tr(
                "History: low to high blocks; · = unavailable",
                "Histórico: blocos baixos a altos; · = indisponível",
                "Historial: bloques bajos a altos; · = no disponible",
            )));
            rows.push(ViewRow::new(lf!(
                "Processes: {}",
                "Processos: {}",
                "Procesos: {}",
                frame.current.processes.as_ref().map_or_else(
                    || tr("N/A", "N/D", "N/D").into(),
                    |p| lf!(
                        "{} visible, {} skipped",
                        "{} visíveis, {} ignorados",
                        "{} visibles, {} omitidos",
                        p.processes.len(),
                        p.skipped
                    )
                )
            )));
            rows
        }
        1 => {
            let mut rows = vec![ViewRow::new(format!("Total {}", bar(frame.cpu_percent())))];
            if let Some(cpu) = &current.cpu {
                rows.extend(cpu.logical.keys().map(|id| {
                    let value = old
                        .cpu
                        .as_ref()
                        .filter(|_| !frame.elapsed.is_zero())
                        .and_then(|prev| cpu.logical_utilization_since(prev, *id));
                    ViewRow::new(format!("CPU {id:<4} {}", bar(value)))
                }));
            }
            rows
        }
        2 => memory_rows(frame),
        3 => current.disks.as_ref().map_or_else(
            || {
                vec![ViewRow::new(tr(
                    "Disk source unavailable",
                    "Fonte de discos indisponível",
                    "Fuente de discos no disponible",
                ))]
            },
            |disks| {
                disks
                    .iter()
                    .map(|(name, disk)| {
                        let r = old
                            .disks
                            .as_ref()
                            .and_then(|d| d.get(name))
                            .and_then(|prev| disk.rates_since(*prev, frame.elapsed));
                        ViewRow {
                            text: lf!(
                                "{}  R {}  W {}",
                                "{}  L {}  E {}",
                                "{}  L {}  E {}",
                                safe_text(Some(name)),
                                rate(r.map(|v| v.read_bytes_per_sec)),
                                rate(r.map(|v| v.write_bytes_per_sec))
                            ),
                            detail: r.map_or_else(
                                || {
                                    tr(
                                        "IOPS unavailable; no compatible baseline",
                                        "IOPS indisponível; sem amostra anterior compatível",
                                        "IOPS no disponible; sin muestra anterior compatible",
                                    )
                                    .into()
                                },
                                |v| {
                                    lf!(
                                        "Read {:.2} IOPS | Write {:.2} IOPS",
                                        "Leitura {:.2} IOPS | Escrita {:.2} IOPS",
                                        "Lectura {:.2} IOPS | Escritura {:.2} IOPS",
                                        v.read_ops_per_sec,
                                        v.write_ops_per_sec
                                    )
                                },
                            ),
                        }
                    })
                    .collect()
            },
        ),
        4 => current.network.as_ref().map_or_else(
            || {
                vec![ViewRow::new(tr(
                    "Network source unavailable",
                    "Fonte de rede indisponível",
                    "Fuente de red no disponible",
                ))]
            },
            |net| {
                net.iter()
                    .map(|(name, iface)| {
                        let r = old
                            .network
                            .as_ref()
                            .and_then(|n| n.get(name))
                            .and_then(|prev| iface.rates_since(prev, frame.elapsed));
                        ViewRow {
                            text: format!(
                                "{} [{}]  RX {}  TX {}",
                                safe_text(Some(name)),
                                safe_text(iface.state.as_deref()),
                                rate(r.map(|v| v.rx_bytes_per_sec)),
                                rate(r.map(|v| v.tx_bytes_per_sec))
                            ),
                            detail: lf!(
                                "ifindex {} | received {} | sent {}",
                                "ifindex {} | recebido {} | enviado {}",
                                "ifindex {} | recibido {} | enviado {}",
                                iface.ifindex,
                                compact(Some(iface.rx_bytes)),
                                compact(Some(iface.tx_bytes))
                            ),
                        }
                    })
                    .collect()
            },
        ),
        5 | 6 => {
            let Some(snapshot) = &frame.current.processes else {
                return vec![ViewRow::new(tr(
                    "Process source unavailable",
                    "Fonte de processos indisponível",
                    "Fuente de procesos no disponible",
                ))];
            };
            let empty = ProcessSnapshot {
                processes: BTreeMap::new(),
                ticks_per_second: snapshot.ticks_per_second,
                skipped: 0,
            };
            let previous = frame.previous.processes.as_ref().unwrap_or(&empty);
            if app.page == 6 {
                return tree_order(&snapshot.processes)
                    .into_iter()
                    .map(|(pid, depth)| {
                        let p = &snapshot.processes[&pid];
                        ViewRow::new(format!(
                            "{}{}{} [{}] {}",
                            "  ".repeat(depth.min(16)),
                            if depth > 16 { "... " } else { "" },
                            pid,
                            p.state,
                            safe_text(Some(&p.name))
                        ))
                    })
                    .collect();
            }
            process_view::rows(
                previous,
                snapshot,
                app.sort,
                (!app.query.is_empty()).then_some(app.query.as_str()),
            )
            .into_iter()
            .map(|(p, cpu)| ViewRow {
                text: format!(
                    "{:>7} {:>9} {:>11} {} {}",
                    p.identity.pid,
                    percent(cpu),
                    compact(p.resident_bytes),
                    p.state,
                    safe_text(Some(&p.name))
                ),
                detail: lf!(
                    "PID {} | PPID {} | UID {} | age {} s | start ticks {}",
                    "PID {} | PPID {} | UID {} | idade {} s | ticks iniciais {}",
                    "PID {} | PPID {} | UID {} | edad {} s | ticks iniciales {}",
                    p.identity.pid,
                    p.parent_pid,
                    p.real_uid
                        .map_or_else(|| tr("N/A", "N/D", "N/D").into(), |v| v.to_string()),
                    p.age_seconds
                        .map_or_else(|| tr("N/A", "N/D", "N/D").into(), |v| format!("{v:.1}")),
                    p.identity.start_ticks
                ),
            })
            .collect()
        }
        _ => Vec::new(),
    }
}

fn render(frame: &mut Frame<'_>, app: &mut App) {
    with_language(app.language, || render_localized(frame, app));
}

fn render_localized(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(GRAPHITE).fg(WHITE)),
        area,
    );
    if area.width < 60 || area.height < 16 {
        frame.render_widget(
            Paragraph::new(tr(
                "Copperlid: enlarge terminal to 60x16. Ctrl+C or q to quit.",
                "Copperlid: amplie o terminal para 60x16. Ctrl+C ou q para sair.",
                "Copperlid: amplía la terminal a 60x16. Ctrl+C o q para salir.",
            )),
            area,
        );
        return;
    }
    let regions = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Min(5),
        Constraint::Length(3),
        Constraint::Length(3),
    ])
    .split(area);
    let mode = if app.paused {
        tr("PAUSED (display)", "PAUSADO (tela)", "PAUSADO (pantalla)")
    } else {
        tr("LIVE", "AO VIVO", "EN VIVO")
    };
    let status = app.latest.as_ref().map_or_else(
        || {
            lf!(
                "Warming up | {mode}",
                "Aguardando amostra | {mode}",
                "Esperando muestra | {mode}",
                mode = mode
            )
        },
        |f| {
            lf!(
                "Sample {} | {:.3}s | {mode}",
                "Amostra {} | {:.3}s | {mode}",
                "Muestra {} | {:.3}s | {mode}",
                f.sequence,
                f.elapsed.as_secs_f64(),
                mode = mode
            )
        },
    );
    frame.render_widget(
        Paragraph::new(format!("Copperlid | {status}"))
            .style(Style::default().fg(MINT).add_modifier(Modifier::BOLD)),
        regions[0],
    );
    let tabs = pages(area.width < 85);
    frame.render_widget(
        Tabs::new(tabs)
            .select(app.page)
            .block(Block::default().borders(Borders::ALL))
            .highlight_style(Style::default().fg(MINT).add_modifier(Modifier::BOLD)),
        regions[1],
    );
    let rows = build_rows(app, usize::from(area.width).saturating_sub(2));
    app.selected = app.selected.min(rows.len().saturating_sub(1));
    let capacity = usize::from(regions[2].height.saturating_sub(2)).max(1);
    let first = app.selected.saturating_sub(capacity.saturating_sub(1));
    let items: Vec<_> = rows
        .iter()
        .enumerate()
        .skip(first)
        .take(capacity)
        .map(|(i, row)| {
            let style = if i == app.selected {
                Style::default().bg(SLATE).fg(MINT)
            } else {
                Style::default().fg(WHITE)
            };
            ListItem::new(Line::from(row.text.as_str())).style(style)
        })
        .collect();
    let title = match app.page {
        3 => tr(
            "Whole device I/O (capacity: copperlid volumes)",
            "E/S de disco (capacidade: copperlid volumes)",
            "E/S de disco (capacidad: copperlid volumes)",
        )
        .into(),
        4 => tr(
            "Interface traffic (not internet-only)",
            "Tráfego de interfaces (não só internet)",
            "Tráfico de interfaces (no solo internet)",
        )
        .into(),
        5 => lf!(
            "PID | CPU% | RSS | S | NAME — {} — {} matches",
            "PID | CPU% | RSS | E | NOME — {} — {} resultados",
            "PID | CPU% | RSS | E | NOMBRE — {} — {} resultados",
            match app.sort {
                Sort::Cpu => "CPU",
                Sort::Memory => tr("Memory", "Memória", "Memoria"),
                Sort::Pid => "PID",
            },
            rows.len()
        ),
        6 => tr(
            "Best-effort process tree",
            "Árvore aproximada de processos",
            "Árbol aproximado de procesos",
        )
        .into(),
        _ => pages(false)[app.page].to_owned(),
    };
    let list = if items.is_empty() {
        List::new([ListItem::new(tr(
            "No matching entries",
            "Nenhuma entrada correspondente",
            "Ninguna entrada coincidente",
        ))])
    } else {
        List::new(items)
    };
    frame.render_widget(
        list.block(Block::default().borders(Borders::ALL).title(title)),
        regions[2],
    );
    let detail = rows.get(app.selected).map_or("", |r| r.detail.as_str());
    let search = if app.page == 5 {
        lf!(
            "Search{}: {}",
            "Busca{}: {}",
            "Buscar{}: {}",
            if app.editing {
                tr(" (editing)", " (editando)", " (editando)")
            } else {
                ""
            },
            safe_text(Some(&app.query))
        )
    } else {
        tr(
            "Read-only | Local | Offline",
            "Somente leitura | Local | Offline",
            "Solo lectura | Local | Sin conexión",
        )
        .into()
    };
    frame.render_widget(
        Paragraph::new(format!("{search}\n{detail}")).block(Block::default().borders(Borders::TOP)),
        regions[3],
    );
    frame.render_widget(Paragraph::new(tr("1-7/Tab: pages | arrows/PgUp/PgDn: select\nSpace: pause | /: search | s: sort | x: clear\nl: language | q/Esc/Ctrl+C: quit", "1-7/Tab: abas | setas/PgUp/PgDn: selecionar\nEspaço: pausa | /: busca | s: ordenar | x: limpar\nl: idioma | q/Esc/Ctrl+C: sair", "1-7/Tab: pestañas | flechas/PgUp/PgDn: elegir\nEspacio: pausa | /: buscar | s: ordenar | x: limpiar\nl: idioma | q/Esc/Ctrl+C: salir")).wrap(Wrap { trim: true }), regions[4]);
}

fn event_loop<B: Backend<Error = io::Error>>(
    engine: &Engine,
    terminal: &mut Terminal<B>,
) -> io::Result<()> {
    let mut app = App::default();
    let mut dirty = true;
    loop {
        dirty |= app.refresh(engine)?;
        if engine.is_finished()? {
            let _ = engine.wait_after(u64::MAX, Duration::ZERO)?;
            return Err(io::Error::other(tr(
                "sampling worker stopped unexpectedly",
                "coletor interrompido inesperadamente",
                "colector detenido inesperadamente",
            )));
        }
        if dirty {
            terminal.draw(|frame| render(frame, &mut app))?;
            dirty = false;
        }
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => {
                    if app.key(key) {
                        return Ok(());
                    }
                    dirty = true;
                }
                Event::Resize(_, _) => dirty = true,
                _ => {}
            }
        }
    }
}

pub(super) fn run() -> io::Result<()> {
    if !cfg!(target_os = "linux") {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            tr(
                "native TUI collection is currently supported only on Linux",
                "coleta nativa da TUI disponível apenas no Linux",
                "recopilación nativa de TUI disponible solo en Linux",
            ),
        ));
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            tr(
                "TUI requires an interactive terminal",
                "TUI requer um terminal interativo",
                "TUI requiere una terminal interactiva",
            ),
        ));
    }
    let mut engine = Engine::start(NativeCollector, Config::default())?;
    let mut guard = TerminalGuard::enter()?;
    let result = {
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        event_loop(&engine, &mut terminal)
    };
    // Restore before joining: native reads can delay the worker's exit.
    let restored = guard.restore();
    let stopped = engine.stop();
    result.and(restored).and(stopped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn language_cycles_without_resetting_navigation_or_search() {
        let mut app = App::default();
        app.change_page(5);
        app.query = "fixture".into();
        app.paused = true;
        app.key(key(KeyCode::Char('l')));
        assert_eq!(app.language, Language::Portuguese);
        assert_eq!(app.page, 5);
        assert_eq!(app.query, "fixture");
        assert!(app.paused);
        with_language(app.language, || assert_eq!(pages(false)[0], "Visão geral"));
        app.key(key(KeyCode::Char('l')));
        assert_eq!(app.language, Language::Spanish);
        app.key(key(KeyCode::Char('l')));
        assert_eq!(app.language, Language::English);
    }

    #[test]
    fn navigation_sort_and_pause() {
        let mut app = App::default();
        app.key(key(KeyCode::BackTab));
        assert_eq!(app.page, 6);
        app.key(key(KeyCode::Tab));
        assert_eq!(app.page, 0);
        app.key(key(KeyCode::Char('6')));
        app.key(key(KeyCode::Char('s')));
        assert_eq!(app.sort, Sort::Memory);
        app.key(key(KeyCode::Char(' ')));
        assert!(app.paused);
        assert!(app.key(key(KeyCode::Char('q'))));
    }

    #[test]
    fn search_does_not_treat_q_as_quit() {
        let mut app = App::default();
        app.key(key(KeyCode::Char('/')));
        assert_eq!(app.page, 5);
        assert!(!app.key(key(KeyCode::Char('q'))));
        assert_eq!(app.query, "q");
        app.key(key(KeyCode::Enter));
        app.key(key(KeyCode::Char('x')));
        assert!(app.query.is_empty());
        assert!(app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)));
    }

    #[test]
    fn history_and_units_distinguish_zero_and_missing() {
        assert_eq!(compact(Some(0)), "0 B");
        assert_eq!(compact(Some(1024)), "1.00 KiB");
        assert_eq!(compact(None), "N/A");
        assert_eq!(
            history_line([Some(0.0), None, Some(100.0)].into_iter(), 3),
            "▁·█"
        );
        assert_eq!(
            history_line([Some(0.0), None, Some(100.0)].into_iter(), 2),
            "·█"
        );
        assert!(bar(None).contains("N/A"));
    }

    #[test]
    fn renders_valid_and_missing_metrics_without_guessing() {
        use copperlid_core::{
            MemoryInfo,
            metrics::{CpuCounters, CpuTimes, MetricsSnapshot},
        };
        use copperlid_engine::Observation;
        use std::time::Instant;
        let at = Instant::now();
        let observe = |ticks, time| {
            Arc::new(Observation {
                at: time,
                metrics: MetricsSnapshot {
                    cpu: Some(CpuTimes {
                        total: CpuCounters([ticks, 0, 0, ticks, 0, 0, 0, 0]),
                        logical: BTreeMap::from([(
                            0,
                            CpuCounters([ticks, 0, 0, ticks, 0, 0, 0, 0]),
                        )]),
                    }),
                    memory: Some(MemoryInfo {
                        total_bytes: Some(100),
                        available_bytes: Some(25),
                        swap_total_bytes: Some(0),
                        swap_free_bytes: Some(0),
                    }),
                    ..MetricsSnapshot::default()
                },
                metrics_error: None,
                processes: None,
                processes_error: Some(io::ErrorKind::PermissionDenied),
            })
        };
        let mut app = App {
            latest: Some(Arc::new(SampleFrame {
                sequence: 1,
                elapsed: Duration::from_secs(1),
                since_start: Duration::from_secs(1),
                previous: observe(10, at),
                current: observe(20, at + Duration::from_secs(1)),
                processes_requested: true,
            })),
            ..App::default()
        };
        let rows = build_rows(&app, 80);
        assert!(rows[0].text.contains("50.00%"));
        assert!(rows[1].text.contains("75.00%"));
        assert!(rows[2].text.contains("N/A"));
        assert!(rows[2].text.contains("0 B"));
        app.change_page(3);
        assert!(build_rows(&app, 80)[0].text.contains("unavailable"));
        app.change_page(5);
        assert!(build_rows(&app, 80)[0].text.contains("unavailable"));
    }

    #[test]
    fn draws_all_pages_and_small_terminal_without_native_io() {
        let mut app = App::default();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        for language in [Language::English, Language::Portuguese, Language::Spanish] {
            app.language = language;
            for page in 0..PAGE_COUNT {
                app.change_page(page);
                app.selected = usize::MAX;
                terminal.draw(|frame| render(frame, &mut app)).unwrap();
                assert_eq!(app.selected, 0);
            }
        }
        let mut small = Terminal::new(TestBackend::new(20, 8)).unwrap();
        small.draw(|frame| render(frame, &mut app)).unwrap();
    }
}
