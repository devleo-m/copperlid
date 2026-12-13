//! Desktop state and read-only views. All OS collection lives in worker threads.

use crate::widgets::{self, bytes, chart, gauge, metric, panel, percent, rate};
use copperlid_collectors::NativeCollector;
use copperlid_core::{
    io_metrics::{VolumeCollector, VolumeInfo},
    metrics::CapacityUsage,
    processes::{ProcessIdentity, ProcessSnapshot, tree_order},
};
use copperlid_engine::{Engine, Frame, HistoryPoint};
use copperlid_presentation::{
    process_view::{self, Sort},
    safe_text,
};
use eframe::egui::{self, RichText, Ui};
use std::{
    collections::BTreeMap,
    io,
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const PAGE_SIZE: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Overview,
    Cpu,
    Memory,
    Storage,
    Network,
    Processes,
    Tree,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Overview,
        Self::Cpu,
        Self::Memory,
        Self::Storage,
        Self::Network,
        Self::Processes,
        Self::Tree,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Storage => "Storage",
            Self::Network => "Network",
            Self::Processes => "Processes",
            Self::Tree => "Process tree",
        }
    }
    fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => "Live resource overview and recent history",
            Self::Cpu => "Non-idle time, excluding I/O wait and including steal",
            Self::Memory => "Estimated physical memory use and swap",
            Self::Storage => "Whole-device activity and on-demand filesystem capacity",
            Self::Network => "Interface traffic, including local and virtual links",
            Self::Processes => "CPU: 100% represents one logical CPU. RSS is not exclusive memory.",
            Self::Tree => "Current parent relationships are best effort, not historical events",
        }
    }
}

struct View {
    page: Page,
    dark: bool,
    paused: bool,
    frame: Option<Arc<Frame>>,
    history: Vec<HistoryPoint>,
    query: String,
    sort: Sort,
    process_page: usize,
    tree_page: usize,
    selected: Option<ProcessIdentity>,
    worker_error: Option<String>,
    finished: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            page: Page::Overview,
            dark: true,
            paused: false,
            frame: None,
            history: Vec::new(),
            query: String::new(),
            sort: Sort::Cpu,
            process_page: 0,
            tree_page: 0,
            selected: None,
            worker_error: None,
            finished: false,
        }
    }
}

impl View {
    fn accept(&mut self, frame: Arc<Frame>, mut history: Vec<HistoryPoint>) {
        if self.paused {
            return;
        }
        history.retain(|p| p.sequence <= frame.sequence);
        self.history = history;
        self.frame = Some(frame);
    }

    fn status(&self) -> &'static str {
        if self.worker_error.is_some() {
            "Collection error"
        } else if self.finished {
            "Collection stopped"
        } else if self.paused {
            "Display paused"
        } else if self
            .frame
            .as_ref()
            .is_some_and(|f| f.current.at.elapsed() > Duration::from_secs(3))
        {
            "Delayed sample"
        } else if self.frame.is_some() {
            "Live"
        } else {
            "Warming up"
        }
    }
}

type VolumeWorker = JoinHandle<io::Result<Vec<VolumeInfo>>>;

#[derive(Default)]
struct Volumes {
    worker: Option<VolumeWorker>,
    result: Option<Vec<VolumeInfo>>,
    observed_at: Option<Instant>,
    error: Option<String>,
    show_read_only: bool,
    show_memory: bool,
}

impl Volumes {
    fn refresh(&mut self) {
        if self.worker.is_some() {
            return;
        }
        self.error = None;
        match thread::Builder::new()
            .name("copperlid-volumes".into())
            .spawn(|| NativeCollector.collect_volumes())
        {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.error = Some(error.kind().to_string()),
        }
    }
    fn poll(&mut self) {
        if !self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        if let Some(worker) = self.worker.take() {
            match worker.join() {
                Ok(Ok(result)) => {
                    self.result = Some(result);
                    self.observed_at = Some(Instant::now());
                    self.error = None;
                }
                Ok(Err(error)) => {
                    self.error = Some(error.kind().to_string());
                    self.result = None;
                    self.observed_at = None;
                }
                Err(_) => {
                    self.error = Some("Volume worker failed".into());
                    self.result = None;
                    self.observed_at = None;
                }
            }
        }
    }
    fn show(&mut self, ui: &mut Ui) {
        panel(ui, |ui| {
            ui.heading("Filesystem capacity");
            ui.weak("Selected local mounts. Available excludes space reserved from ordinary users. Do not sum mounts.");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(self.worker.is_none(), egui::Button::new("Refresh volumes"))
                    .clicked()
                {
                    self.refresh();
                }
                ui.checkbox(&mut self.show_read_only, "Read-only images");
                ui.checkbox(&mut self.show_memory, "Memory filesystems");
            });
            if self.worker.is_some() {
                ui.label("Refreshing... previous results may be stale");
            }
            if let Some(error) = &self.error {
                ui.label(format!("Unavailable: {error}"));
            }
            if let Some(at) = self.observed_at {
                ui.weak(format!(
                    "Last successful refresh received {} s ago",
                    at.elapsed().as_secs()
                ));
            }
            let Some(volumes) = &self.result else {
                ui.weak("Refresh to query volumes outside the render thread.");
                return;
            };
            let mut visible = 0;
            for v in volumes
                .iter()
                .filter(|v| volume_visible(v, self.show_read_only, self.show_memory))
            {
                visible += 1;
                ui.separator();
                ui.label(RichText::new(safe_text(Some(&v.mount_point))).strong());
                ui.weak(safe_text(Some(&v.filesystem)));
                if let Some(cap) = v.capacity {
                    ui.label(format!(
                        "{} used / {} total",
                        bytes(Some(cap.used_bytes)),
                        bytes(Some(cap.total_bytes))
                    ));
                    ui.label(format!(
                        "{} available  |  {} free  |  {} utilization",
                        bytes(Some(cap.available_bytes)),
                        bytes(Some(cap.free_bytes)),
                        percent(cap.utilization())
                    ));
                    gauge(ui, cap.utilization());
                } else {
                    ui.label("Capacity unavailable");
                }
            }
            if visible == 0 {
                ui.weak("No volumes match the selected filters");
            }
        });
    }
}

impl Drop for Volumes {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn volume_visible(volume: &VolumeInfo, show_read_only: bool, show_memory: bool) -> bool {
    (show_read_only || !matches!(volume.filesystem.as_str(), "squashfs" | "erofs"))
        && (show_memory || volume.filesystem != "tmpfs")
}

pub struct Desktop {
    engine: Engine,
    view: View,
    volumes: Volumes,
}

impl Desktop {
    pub fn new(engine: Engine) -> Self {
        Self {
            engine,
            view: View::default(),
            volumes: Volumes::default(),
        }
    }

    fn poll(&mut self) {
        let result = (|| -> io::Result<()> {
            let latest = self.engine.latest()?;
            if !self.view.paused
                && let Some(frame) = latest.as_ref()
                && self
                    .view
                    .frame
                    .as_ref()
                    .is_none_or(|old| old.sequence != frame.sequence)
            {
                self.view.accept(Arc::clone(frame), self.engine.history()?);
            }
            self.view.finished = self.engine.is_finished()?;
            if self.view.finished {
                let sequence = latest.as_ref().map_or(0, |frame| frame.sequence);
                self.engine.wait_after(sequence, Duration::ZERO)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.view.worker_error = Some(error.kind().to_string());
        }
        self.volumes.poll();
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.engine.request_stop();
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        draw(ctx, &mut self.view, &mut self.volumes);
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

fn draw(ctx: &egui::Context, view: &mut View, volumes: &mut Volumes) {
    egui::SidePanel::left("navigation")
        .exact_width(186.0)
        .resizable(false)
        .show(ctx, |ui| {
            ui.add_space(14.0);
            ui.label(
                RichText::new("copperlid")
                    .size(26.0)
                    .strong()
                    .color(widgets::accent(ui)),
            );
            ui.weak("Understand your machine.");
            ui.add_space(22.0);
            ui.weak("MONITOR");
            for page in Page::ALL {
                if ui
                    .add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(page.name()).selected(view.page == page),
                    )
                    .clicked()
                {
                    view.page = page;
                }
            }
            ui.add_space(18.0);
            ui.separator();
            ui.weak("APPEARANCE");
            if ui
                .button(if view.dark {
                    "Light theme"
                } else {
                    "Dark theme"
                })
                .clicked()
            {
                view.dark = !view.dark;
                widgets::apply_theme(ctx, view.dark);
            }
            ui.weak(concat!(
                "Version ",
                env!("CARGO_PKG_VERSION"),
                " / pre-alpha"
            ));
        });
    egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.weak("Read-only  /  Local  /  Offline");
            ui.separator();
            if let Some(frame) = &view.frame {
                ui.weak(format!(
                    "Sample #{}  /  {:.3} s interval  /  {} s old",
                    frame.sequence,
                    frame.elapsed.as_secs_f64(),
                    frame.current.at.elapsed().as_secs()
                ));
            } else {
                ui.weak("No sample yet");
            }
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::same(20))).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(view.page.name()).size(29.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(if view.paused { "Resume" } else { "Pause display" }).clicked() { view.paused = !view.paused; }
                ui.label(RichText::new(view.status()).color(widgets::accent(ui)));
            });
        });
        ui.weak(view.page.subtitle());
        if let Some(error) = &view.worker_error { ui.label(format!("Worker error: {error}")); }
        if view.paused { ui.label("Display frozen; sampling continues. Volume refresh remains independent."); }
        ui.add_space(10.0);
        let frame = view.frame.clone();
        egui::ScrollArea::vertical().id_salt(view.page.name()).auto_shrink([false, false]).show(ui, |ui| {
            if let Some(frame) = frame.as_deref() {
                if let Some(error) = frame.current.metrics_error { ui.label(format!("Metrics source: {error:?}")); }
                if let Some(error) = frame.current.processes_error { ui.label(format!("Process source: {error:?}")); }
                match view.page {
                    Page::Overview => overview(ui, frame, &view.history),
                    Page::Cpu => cpu(ui, frame, &view.history),
                    Page::Memory => memory(ui, frame, &view.history),
                    Page::Storage => storage(ui, frame),
                    Page::Network => network(ui, frame),
                    Page::Processes => processes(ui, frame, view),
                    Page::Tree => tree(ui, frame, view),
                }
            } else { panel(ui, |ui| { ui.heading("Waiting for a measurement"); ui.label("The first interval needs two observations. No values are fabricated."); }); }
            if view.page == Page::Storage { volumes.show(ui); }
        });
    });
}

fn memory_card(ui: &mut Ui, title: &str, total: Option<u64>, available: Option<u64>) {
    let usage = CapacityUsage::from_total_available(total, available);
    metric(
        ui,
        title,
        usage.percent,
        &format!("{} used / {} total", bytes(usage.used_bytes), bytes(total)),
    );
    ui.weak(format!("{} available", bytes(available)));
}

fn overview(ui: &mut Ui, frame: &Frame, history: &[HistoryPoint]) {
    let mem = frame.current.metrics.memory.unwrap_or_default();
    let cpu_detail = frame.current.metrics.cpu.as_ref().map_or_else(
        || "CPU topology unavailable".into(),
        |c| format!("{} logical CPUs observed", c.logical.len()),
    );
    if ui.available_width() >= 760.0 {
        ui.columns(3, |cols| {
            metric(
                &mut cols[0],
                "CPU utilization",
                frame.cpu_percent(),
                &cpu_detail,
            );
            memory_card(
                &mut cols[1],
                "Physical memory",
                mem.total_bytes,
                mem.available_bytes,
            );
            memory_card(
                &mut cols[2],
                "Swap",
                mem.swap_total_bytes,
                mem.swap_free_bytes,
            );
        });
    } else {
        metric(ui, "CPU utilization", frame.cpu_percent(), &cpu_detail);
        memory_card(ui, "Physical memory", mem.total_bytes, mem.available_bytes);
        memory_card(ui, "Swap", mem.swap_total_bytes, mem.swap_free_bytes);
    }
    ui.add_space(6.0);
    chart(ui, "CPU history", history, |p| p.cpu_percent);
    chart(ui, "Memory history", history, |p| p.ram_percent);
    panel(ui, |ui| {
        ui.heading("Process activity");
        if let Some(current) = &frame.current.processes {
            ui.weak(format!(
                "{} visible / {} skipped",
                current.processes.len(),
                current.skipped
            ));
            let empty = empty_snapshot(current);
            let old = frame.previous.processes.as_ref().unwrap_or(&empty);
            for (p, cpu) in process_view::rows(old, current, Sort::Cpu, None)
                .into_iter()
                .take(5)
            {
                ui.horizontal_wrapped(|ui| {
                    ui.label(safe_text(Some(&p.name)));
                    ui.weak(format!("PID {}", p.identity.pid));
                    ui.label(percent(cpu));
                    ui.weak(bytes(p.resident_bytes));
                });
            }
        } else {
            ui.label("Processes unavailable");
        }
    });
}

fn cpu(ui: &mut Ui, frame: &Frame, history: &[HistoryPoint]) {
    metric(
        ui,
        "Total CPU",
        frame.cpu_percent(),
        "Aggregate non-idle utilization",
    );
    chart(ui, "CPU history", history, |p| p.cpu_percent);
    panel(ui, |ui| {
        ui.heading("Logical processors");
        let Some(current) = &frame.current.metrics.cpu else {
            ui.label("Unavailable");
            return;
        };
        for id in current.logical.keys() {
            let usage = if frame.elapsed.is_zero() {
                None
            } else {
                frame
                    .previous
                    .metrics
                    .cpu
                    .as_ref()
                    .and_then(|old| current.logical_utilization_since(old, *id))
            };
            ui.horizontal(|ui| {
                ui.label(format!("CPU {id}"));
                ui.label(percent(usage));
            });
            gauge(ui, usage);
        }
    });
}

fn memory(ui: &mut Ui, frame: &Frame, history: &[HistoryPoint]) {
    let m = frame.current.metrics.memory.unwrap_or_default();
    memory_card(ui, "Physical memory", m.total_bytes, m.available_bytes);
    chart(ui, "RAM history", history, |p| p.ram_percent);
    memory_card(ui, "Swap", m.swap_total_bytes, m.swap_free_bytes);
    chart(ui, "Swap history", history, |p| p.swap_percent);
}

fn storage(ui: &mut Ui, frame: &Frame) {
    panel(ui, |ui| {
        ui.heading("Device activity");
        ui.weak("Per device; physical and logical devices may overlap.");
        let Some(disks) = &frame.current.metrics.disks else {
            ui.label("Unavailable");
            return;
        };
        if disks.is_empty() {
            ui.label("No matching devices");
        }
        for (name, counters) in disks {
            let rates = frame
                .previous
                .metrics
                .disks
                .as_ref()
                .and_then(|old| old.get(name))
                .and_then(|old| counters.rates_since(*old, frame.elapsed));
            ui.separator();
            ui.label(RichText::new(safe_text(Some(name))).strong());
            ui.columns(2, |cols| {
                cols[0].weak("Read");
                cols[0].label(rate(rates.map(|r| r.read_bytes_per_sec)));
                cols[0].weak(rates.map_or_else(
                    || "IOPS unavailable".into(),
                    |r| format!("{:.2} IOPS", r.read_ops_per_sec),
                ));
                cols[1].weak("Write");
                cols[1].label(rate(rates.map(|r| r.write_bytes_per_sec)));
                cols[1].weak(rates.map_or_else(
                    || "IOPS unavailable".into(),
                    |r| format!("{:.2} IOPS", r.write_ops_per_sec),
                ));
            });
        }
    });
}

fn network(ui: &mut Ui, frame: &Frame) {
    panel(ui, |ui| {
        ui.heading("Network interfaces");
        ui.weak("Counters include local traffic; interface totals must not be summed.");
        let Some(network) = &frame.current.metrics.network else {
            ui.label("Unavailable");
            return;
        };
        if network.is_empty() {
            ui.label("No matching interfaces");
        }
        for (name, interface) in network {
            let rates = frame
                .previous
                .metrics
                .network
                .as_ref()
                .and_then(|old| old.get(name))
                .and_then(|old| interface.rates_since(old, frame.elapsed));
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(safe_text(Some(name))).strong());
                ui.weak(format!(
                    "ifindex {} / {}",
                    interface.ifindex,
                    safe_text(interface.state.as_deref())
                ));
            });
            ui.columns(2, |cols| {
                cols[0].weak("Receive");
                cols[0].label(rate(rates.map(|r| r.rx_bytes_per_sec)));
                cols[0].weak(format!("{} cumulative", bytes(Some(interface.rx_bytes))));
                cols[1].weak("Transmit");
                cols[1].label(rate(rates.map(|r| r.tx_bytes_per_sec)));
                cols[1].weak(format!("{} cumulative", bytes(Some(interface.tx_bytes))));
            });
        }
    });
}

fn empty_snapshot(current: &ProcessSnapshot) -> ProcessSnapshot {
    ProcessSnapshot {
        processes: BTreeMap::new(),
        ticks_per_second: current.ticks_per_second,
        skipped: 0,
    }
}

fn page_bounds(count: usize, page: &mut usize) -> std::ops::Range<usize> {
    *page = (*page).min(count.saturating_sub(1) / PAGE_SIZE);
    let start = *page * PAGE_SIZE;
    start..start.saturating_add(PAGE_SIZE).min(count)
}

fn pager(ui: &mut Ui, count: usize, page: &mut usize) -> std::ops::Range<usize> {
    page_bounds(count, page);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(*page > 0, egui::Button::new("Previous"))
            .clicked()
        {
            *page -= 1;
        }
        if ui
            .add_enabled(
                *page < count.saturating_sub(1) / PAGE_SIZE,
                egui::Button::new("Next"),
            )
            .clicked()
        {
            *page += 1;
        }
        ui.weak(format!(
            "Page {} / {}  ·  {count} results",
            *page + 1,
            count.div_ceil(PAGE_SIZE).max(1)
        ));
    });
    page_bounds(count, page)
}

fn selected_process(
    snapshot: &ProcessSnapshot,
    identity: ProcessIdentity,
) -> Option<&copperlid_core::processes::ProcessInfo> {
    snapshot
        .processes
        .get(&identity.pid)
        .filter(|p| p.identity == identity)
}

fn processes(ui: &mut Ui, frame: &Frame, view: &mut View) {
    let Some(current) = &frame.current.processes else {
        ui.label("Processes unavailable");
        return;
    };
    let empty = empty_snapshot(current);
    let old = frame.previous.processes.as_ref().unwrap_or(&empty);
    panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut view.query)
                        .hint_text("Search name or exact PID")
                        .desired_width(220.0)
                        .char_limit(128),
                )
                .changed()
            {
                view.process_page = 0;
            }
            if ui.button("Clear").clicked() {
                view.query.clear();
                view.process_page = 0;
            }
            let previous = view.sort;
            ui.selectable_value(&mut view.sort, Sort::Cpu, "CPU");
            ui.selectable_value(&mut view.sort, Sort::Memory, "Memory");
            ui.selectable_value(&mut view.sort, Sort::Pid, "PID");
            if previous != view.sort {
                view.process_page = 0;
            }
        });
        ui.weak(format!(
            "{} visible / {} skipped",
            current.processes.len(),
            current.skipped
        ));
        let rows = process_view::rows(
            old,
            current,
            view.sort,
            Some(view.query.as_str()).filter(|s| !s.is_empty()),
        );
        let range = pager(ui, rows.len(), &mut view.process_page);
        egui::ScrollArea::horizontal()
            .id_salt("process-table")
            .show(ui, |ui| {
                egui::Grid::new("process-grid")
                    .striped(true)
                    .min_col_width(50.0)
                    .spacing([15.0, 6.0])
                    .show(ui, |ui| {
                        for heading in ["PID", "Name", "State", "CPU", "RSS"] {
                            ui.strong(heading);
                        }
                        ui.end_row();
                        for (p, cpu) in &rows[range] {
                            if ui
                                .selectable_label(
                                    view.selected == Some(p.identity),
                                    p.identity.pid.to_string(),
                                )
                                .clicked()
                            {
                                view.selected = Some(p.identity);
                            }
                            ui.label(safe_text(Some(&p.name)));
                            ui.label(p.state.to_string());
                            ui.label(percent(*cpu));
                            ui.label(bytes(p.resident_bytes));
                            ui.end_row();
                        }
                    });
            });
        if rows.is_empty() {
            ui.weak("No matching processes");
        }
    });
    if let Some(identity) = view.selected {
        panel(ui, |ui| {
            ui.heading("Selected process");
            if let Some(p) = selected_process(current, identity) {
                ui.label(RichText::new(safe_text(Some(&p.name))).strong());
                ui.label(format!(
                    "PID {}  /  PPID {}  /  State {}",
                    p.identity.pid, p.parent_pid, p.state
                ));
                ui.label(format!(
                    "Real UID: {}",
                    p.real_uid
                        .map_or_else(|| "Unavailable".into(), |v| v.to_string())
                ));
                ui.label(format!(
                    "Age: {}",
                    p.age_seconds
                        .map_or_else(|| "Unavailable".into(), |v| format!("{v:.1} s"))
                ));
                ui.label(format!("Start ticks: {}", p.identity.start_ticks));
                ui.label(format!(
                    "CPU: {}  /  RSS: {}",
                    percent(process_view::cpu_usage(p, old, current)),
                    bytes(p.resident_bytes)
                ));
            } else {
                ui.label("Selected process exited, is inaccessible, or PID was reused.");
            }
            if ui.button("Clear selection").clicked() {
                view.selected = None;
            }
        });
    }
}

fn tree(ui: &mut Ui, frame: &Frame, view: &mut View) {
    let Some(current) = &frame.current.processes else {
        ui.label("Processes unavailable");
        return;
    };
    panel(ui, |ui| {
        let order = tree_order(&current.processes);
        let range = pager(ui, order.len(), &mut view.tree_page);
        for &(pid, depth) in &order[range] {
            let p = &current.processes[&pid];
            let indent = "  ".repeat(depth.min(16));
            let marker = if depth > 16 { "... " } else { "" };
            ui.label(
                RichText::new(format!(
                    "{indent}{marker}{pid}  {}  [PPID {} / {}]",
                    safe_text(Some(&p.name)),
                    p.parent_pid,
                    p.state
                ))
                .monospace(),
            );
        }
        if order.is_empty() {
            ui.weak("No visible processes");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use copperlid_core::{metrics::MetricsSnapshot, processes::ProcessInfo};
    use copperlid_engine::Observation;

    fn observation() -> Arc<Observation> {
        Arc::new(Observation {
            at: Instant::now(),
            metrics: MetricsSnapshot::default(),
            metrics_error: None,
            processes: None,
            processes_error: None,
        })
    }
    fn frame(sequence: u64) -> Arc<Frame> {
        Arc::new(Frame {
            sequence,
            elapsed: Duration::from_secs(1),
            since_start: Duration::from_secs(sequence),
            previous: observation(),
            current: observation(),
            processes_requested: true,
        })
    }

    #[test]
    fn pause_keeps_frame_and_history() {
        let mut view = View::default();
        view.accept(frame(1), Vec::new());
        view.paused = true;
        view.accept(frame(2), Vec::new());
        assert_eq!(view.frame.as_ref().unwrap().sequence, 1);
        view.paused = false;
        view.accept(frame(2), Vec::new());
        assert_eq!(view.frame.as_ref().unwrap().sequence, 2);
    }

    #[test]
    fn pagination_clamps_after_filter_changes() {
        let mut page = usize::MAX;
        assert_eq!(page_bounds(81, &mut page), 80..81);
        assert_eq!(page_bounds(3, &mut page), 0..3);
        assert_eq!(page_bounds(0, &mut page), 0..0);
    }

    #[test]
    fn selection_rejects_reused_pid() {
        let identity = ProcessIdentity {
            pid: 42,
            start_ticks: 2,
        };
        let process = ProcessInfo {
            identity,
            parent_pid: 1,
            name: "fixture".into(),
            state: 'S',
            real_uid: None,
            resident_bytes: None,
            age_seconds: None,
            cpu_ticks: 0,
            observed_at: Instant::now(),
        };
        let snapshot = ProcessSnapshot {
            processes: BTreeMap::from([(42, process)]),
            ticks_per_second: 100,
            skipped: 0,
        };
        assert!(selected_process(&snapshot, identity).is_some());
        assert!(
            selected_process(
                &snapshot,
                ProcessIdentity {
                    start_ticks: 1,
                    ..identity
                }
            )
            .is_none()
        );
    }

    #[test]
    fn volume_filters_hide_images_and_memory_by_default() {
        let v = VolumeInfo {
            mount_point: "/fixture".into(),
            filesystem: "squashfs".into(),
            capacity: None,
        };
        assert!(!volume_visible(&v, false, false));
        assert!(volume_visible(&v, true, false));
        let v = VolumeInfo {
            filesystem: "tmpfs".into(),
            ..v
        };
        assert!(!volume_visible(&v, true, false));
        assert!(volume_visible(&v, false, true));
    }

    #[test]
    fn all_pages_render_headlessly_with_missing_sources() {
        let ctx = egui::Context::default();
        let mut view = View::default();
        view.accept(frame(1), Vec::new());
        let mut volumes = Volumes::default();
        for page in Page::ALL {
            view.page = page;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 600.0),
                )),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| draw(ctx, &mut view, &mut volumes));
            assert!(!output.shapes.is_empty());
        }
    }
}
