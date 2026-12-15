//! Desktop state and read-only views. All OS collection lives in worker threads.

use crate::brand::Brand;
use crate::localize::{lf, tr};
use crate::widgets::{self, bytes, chart, gauge, metric, panel, percent, rate};
use copperlid_collectors::NativeCollector;
use copperlid_core::{
    io_metrics::{VolumeCollector, VolumeInfo},
    metrics::CapacityUsage,
    processes::{ProcessIdentity, ProcessSnapshot, tree_order},
};
use copperlid_engine::{Engine, Frame, HistoryPoint};
use copperlid_presentation::{
    export::{self, Format},
    locale::Language,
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
    Guide,
    Settings,
}

impl Page {
    const ALL: [Self; 9] = [
        Self::Overview,
        Self::Cpu,
        Self::Memory,
        Self::Storage,
        Self::Network,
        Self::Processes,
        Self::Tree,
        Self::Guide,
        Self::Settings,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Overview => tr("Overview", "Visão geral", "Vista general"),
            Self::Cpu => "CPU",
            Self::Memory => tr("Memory", "Memória", "Memoria"),
            Self::Storage => tr("Storage", "Armazenamento", "Almacenamiento"),
            Self::Network => tr("Network", "Rede", "Red"),
            Self::Processes => tr("Processes", "Processos", "Procesos"),
            Self::Tree => tr("Process tree", "Árvore de processos", "Árbol de procesos"),
            Self::Guide => tr("Guide", "Guia", "Guía"),
            Self::Settings => tr("Settings", "Configurações", "Configuración"),
        }
    }
    fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => tr(
                "Live resource overview and recent history",
                "Visão geral dos recursos e histórico recente",
                "Vista de recursos en vivo e historial reciente",
            ),
            Self::Cpu => tr(
                "Non-idle time, excluding I/O wait and including steal",
                "Tempo não ocioso, sem espera de E/S e com steal",
                "Tiempo no inactivo, sin espera de E/S y con steal",
            ),
            Self::Memory => tr(
                "Estimated physical memory use and swap",
                "Uso estimado de memória física e swap",
                "Uso estimado de memoria física y swap",
            ),
            Self::Storage => tr(
                "Whole-device activity and on-demand filesystem capacity",
                "Atividade dos dispositivos e capacidade sob demanda",
                "Actividad de dispositivos y capacidad bajo demanda",
            ),
            Self::Network => tr(
                "Interface traffic, including local and virtual links",
                "Tráfego de interfaces, inclusive locais e virtuais",
                "Tráfico de interfaces, incluidas locales y virtuales",
            ),
            Self::Processes => tr(
                "CPU: 100% represents one logical CPU. RSS is not exclusive memory.",
                "CPU: 100% equivale a uma CPU lógica. RSS não é memória exclusiva.",
                "CPU: 100% equivale a una CPU lógica. RSS no es memoria exclusiva.",
            ),
            Self::Tree => tr(
                "Current parent relationships are best effort, not historical events",
                "Relações atuais de parentesco, não eventos históricos",
                "Relaciones actuales de parentesco, no eventos históricos",
            ),
            Self::Guide => tr(
                "Understand metrics and privacy",
                "Entenda métricas e privacidade",
                "Comprende las métricas y la privacidad",
            ),
            Self::Settings => tr(
                "Personalize your session",
                "Personalize sua sessão",
                "Personaliza tu sesión",
            ),
        }
    }
}

struct View {
    page: Page,
    language: Language,
    export_message: Option<Result<(), ()>>,
    brand: Option<Brand>,
    collapsed: bool,
    export_open: bool,
    export_path: String,
    save_worker: Option<JoinHandle<io::Result<()>>>,
    save_result: Option<Result<(), io::ErrorKind>>,
    dark: bool,
    paused: bool,
    frame: Option<Arc<Frame>>,
    history: Vec<HistoryPoint>,
    query: String,
    show_all_interfaces: bool,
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
            language: Language::English,
            export_message: None,
            brand: None,
            collapsed: false,
            export_open: false,
            export_path: String::new(),
            save_worker: None,
            save_result: None,
            dark: true,
            paused: false,
            frame: None,
            history: Vec::new(),
            query: String::new(),
            show_all_interfaces: false,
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
            tr(
                "Collection error",
                "Erro de coleta",
                "Error de recopilación",
            )
        } else if self.finished {
            tr(
                "Collection stopped",
                "Coleta encerrada",
                "Recopilación detenida",
            )
        } else if self.paused {
            tr("Display paused", "Exibição pausada", "Vista en pausa")
        } else if self
            .frame
            .as_ref()
            .is_some_and(|f| f.current.at.elapsed() > Duration::from_secs(3))
        {
            tr("Delayed sample", "Amostra atrasada", "Muestra retrasada")
        } else if self.frame.is_some() {
            tr("Live", "Ao vivo", "En vivo")
        } else {
            tr("Warming up", "Iniciando", "Iniciando")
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
            widgets::heading_help(
                ui,
                tr(
                    "Filesystem capacity",
                    "Capacidade dos volumes",
                    "Capacidad de los volúmenes",
                ),
                tr(
                    "Used is allocated space; available excludes reserved blocks. Capacity is not I/O activity.",
                    "Usado é o espaço alocado; disponível exclui blocos reservados. Capacidade não é atividade de E/S.",
                    "Usado es espacio asignado; disponible excluye bloques reservados. Capacidad no es actividad de E/S.",
                ),
            );
            ui.weak(tr("Selected local mounts. Available excludes space reserved from ordinary users. Do not sum mounts.", "Montagens locais selecionadas. O espaço disponível exclui reservas. Não some montagens.", "Montajes locales seleccionados. El espacio disponible excluye reservas. No sume montajes."));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.worker.is_none(),
                        egui::Button::new(tr(
                            "Refresh volumes",
                            "Atualizar volumes",
                            "Actualizar volúmenes",
                        )),
                    )
                    .clicked()
                {
                    self.refresh();
                }
                ui.checkbox(
                    &mut self.show_read_only,
                    tr(
                        "Read-only images",
                        "Imagens somente leitura",
                        "Imágenes de solo lectura",
                    ),
                );
                ui.checkbox(
                    &mut self.show_memory,
                    tr(
                        "Memory filesystems",
                        "Sistemas em memória",
                        "Sistemas en memoria",
                    ),
                );
            });
            if self.worker.is_some() {
                ui.label(tr(
                    "Refreshing... previous results may be stale",
                    "Atualizando... resultados anteriores podem estar desatualizados",
                    "Actualizando... los resultados anteriores pueden estar desactualizados",
                ));
            }
            if let Some(error) = &self.error {
                ui.label(lf!(
                    "Unavailable: {}",
                    "Indisponível: {}",
                    "No disponible: {}",
                    error
                ));
            }
            if let Some(at) = self.observed_at {
                ui.weak(lf!(
                    "Last successful refresh received {} s ago",
                    "Última atualização recebida há {} s",
                    "Última actualización recibida hace {} s",
                    at.elapsed().as_secs()
                ));
            }
            let Some(volumes) = &self.result else {
                ui.weak(tr(
                    "Waiting for volume information.",
                    "Aguardando informações dos volumes.",
                    "Esperando información de los volúmenes.",
                ));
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
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(percent(cap.utilization()))
                                .size(26.0)
                                .strong(),
                        );
                        ui.label(lf!(
                            "{} used of {} total",
                            "{} usados de {} no total",
                            "{} usados de {} en total",
                            bytes(Some(cap.used_bytes)),
                            bytes(Some(cap.total_bytes))
                        ));
                    });
                    gauge(ui, cap.utilization());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(lf!(
                            "Available: {}",
                            "Disponível: {}",
                            "Disponible: {}",
                            bytes(Some(cap.available_bytes))
                        ));
                        ui.weak(lf!(
                            "Free incl. reserved: {}",
                            "Livre incl. reservas: {}",
                            "Libre incl. reservas: {}",
                            bytes(Some(cap.free_bytes))
                        ));
                    });
                } else {
                    ui.label(tr(
                        "Capacity unavailable",
                        "Capacidade indisponível",
                        "Capacidad no disponible",
                    ));
                }
            }
            if visible == 0 {
                ui.weak(tr(
                    "No volumes match the selected filters",
                    "Nenhum volume corresponde aos filtros",
                    "Ningún volumen coincide con los filtros",
                ));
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
    pub fn new(engine: Engine, language: Language) -> Self {
        Self {
            engine,
            view: View {
                language,
                ..View::default()
            },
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
        // Query once automatically on the storage page; subsequent refresh is explicit.
        // Keep native collection out of draw() and headless rendering tests.
        if self.view.page == Page::Storage
            && self.volumes.result.is_none()
            && self.volumes.worker.is_none()
            && self.volumes.error.is_none()
        {
            self.volumes.refresh();
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.engine.request_stop();
        if let Some(worker) = self.view.save_worker.take() {
            let _ = worker.join();
        }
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
    if view
        .save_worker
        .as_ref()
        .is_some_and(JoinHandle::is_finished)
        && let Some(worker) = view.save_worker.take()
    {
        view.save_result = Some(match worker.join() {
            Ok(result) => result.map_err(|error| error.kind()),
            Err(_) => Err(io::ErrorKind::Other),
        });
    }
    crate::localize::with_language(view.language, || draw_localized(ctx, view, volumes));
}

fn draw_localized(ctx: &egui::Context, view: &mut View, volumes: &mut Volumes) {
    if view.brand.is_none() {
        view.brand = Some(Brand::new(ctx));
    }
    egui::SidePanel::left("navigation")
        .exact_width(if view.collapsed { 62.0 } else { 224.0 })
        .resizable(false)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("navigation-scroll")
                .show(ui, |ui| {
                    ui.add_space(10.0);
                    if view.collapsed {
                        ui.vertical_centered(|ui| {
                            if let Some(brand) = &view.brand {
                                brand.show(ui, true, view.dark);
                            }
                            if widgets::sidebar_toggle(ui, true) {
                                view.collapsed = false;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            if let Some(brand) = &view.brand {
                                brand.show(ui, false, view.dark);
                            }
                            if widgets::sidebar_toggle(ui, false) {
                                view.collapsed = true;
                            }
                        });
                    }
                    ui.add_space(16.0);
                    if !view.collapsed {
                        ui.weak(tr("MONITOR", "MONITORAMENTO", "MONITORIZACIÓN"));
                    }
                    if let Some(brand) = &view.brand {
                        for (index, page) in Page::ALL.into_iter().enumerate() {
                            if index == 7 || index == 8 {
                                ui.add_space(8.0);
                                ui.separator();
                                if !view.collapsed {
                                    ui.weak(if index == 7 {
                                        tr("LEARN", "APRENDIZADO", "APRENDIZAJE")
                                    } else {
                                        tr("PREFERENCES", "PREFERÊNCIAS", "PREFERENCIAS")
                                    });
                                }
                            }
                            if brand.navigation(
                                ui,
                                index,
                                page.name(),
                                view.page == page,
                                view.collapsed,
                            ) {
                                view.page = page;
                            }
                        }
                    }
                    if !view.collapsed {
                        ui.add_space(10.0);
                        ui.weak(lf!(
                            "Version {} / pre-alpha",
                            "Versão {} / pré-alfa",
                            "Versión {} / prealfa",
                            env!("CARGO_PKG_VERSION")
                        ));
                    }
                });
        });
    egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.weak(tr(
                "Read-only  /  Local  /  Offline",
                "Somente leitura  /  Local  /  Offline",
                "Solo lectura  /  Local  /  Sin conexión",
            ));
            ui.separator();
            if let Some(frame) = &view.frame {
                ui.weak(lf!(
                    "Sample #{}  /  {:.3} s interval  /  {} s old",
                    "Amostra #{}  /  intervalo {:.3} s  /  há {} s",
                    "Muestra #{}  /  intervalo {:.3} s  /  hace {} s",
                    frame.sequence,
                    frame.elapsed.as_secs_f64(),
                    frame.current.at.elapsed().as_secs()
                ));
            } else {
                ui.weak(tr(
                    "No sample yet",
                    "Sem amostra ainda",
                    "Sin muestra todavía",
                ));
            }
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(egui::Margin::same(20))).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(view.page.name()).size(29.0).strong());
            if !matches!(view.page, Page::Guide | Page::Settings) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(if view.paused { tr("Resume", "Retomar", "Reanudar") } else { tr("Pause display", "Pausar exibição", "Pausar vista") }).clicked() { view.paused = !view.paused; }
                let color = if view.worker_error.is_some() || view.finished { if view.dark { egui::Color32::from_rgb(244, 160, 151) } else { egui::Color32::from_rgb(150, 41, 38) } } else if view.paused || view.frame.as_ref().is_none_or(|f| f.current.at.elapsed() > Duration::from_secs(3)) { widgets::swap_color(ui) } else { widgets::accent(ui) };
                ui.label(RichText::new(view.status()).color(color).strong());
            });
            }
        });
        ui.weak(view.page.subtitle());
        if view.page == Page::Overview {
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(view.frame.is_some(), egui::Button::new(tr("Export report", "Exportar relatório", "Exportar informe")).selected(view.export_open)).clicked() { view.export_open = !view.export_open; }
            });
        }
        if let Some(error) = &view.worker_error { ui.label(lf!("Worker error: {}", "Erro da thread: {}", "Error del hilo: {}", error)); }
        if view.paused && !matches!(view.page, Page::Guide | Page::Settings) { ui.label(tr("Display frozen; sampling continues. Volume refresh remains independent.", "Exibição congelada; a coleta continua. Volumes são atualizados separadamente.", "Vista congelada; la recopilación continúa. Los volúmenes se actualizan aparte.")); }
        ui.add_space(10.0);
        let frame = view.frame.clone();
        egui::ScrollArea::vertical().id_salt(view.page as u8).auto_shrink([false, false]).show(ui, |ui| {
            if view.page == Page::Settings {
                settings(ui, ctx, view);
                return;
            }
            if view.page == Page::Guide {
                guide(ui);
                return;
            }
            if let Some(frame) = frame.as_deref() {
                if view.page == Page::Overview && view.export_open { export_panel(ui, frame, view); }
                if let Some(error) = frame.current.metrics_error { ui.label(lf!("Metrics source: {:?}", "Fonte de métricas: {:?}", "Fuente de métricas: {:?}", error)); }
                if let Some(error) = frame.current.processes_error { ui.label(lf!("Process source: {:?}", "Fonte de processos: {:?}", "Fuente de procesos: {:?}", error)); }
                match view.page {
                    Page::Overview => overview(ui, frame, &view.history),
                    Page::Cpu => cpu(ui, frame, &view.history),
                    Page::Memory => memory(ui, frame, &view.history),
                    Page::Storage => { volumes.show(ui); storage(ui, frame); },
                    Page::Network => network(ui, frame, &mut view.show_all_interfaces),
                    Page::Processes => processes(ui, frame, view),
                    Page::Tree => tree(ui, frame, view),
                    Page::Guide | Page::Settings => {},
                }
            } else { panel(ui, |ui| { ui.heading(tr("Waiting for a measurement", "Aguardando medição", "Esperando medición")); ui.label(tr("The first interval needs two observations. No values are fabricated.", "O primeiro intervalo requer duas observações. Nenhum valor é inventado.", "El primer intervalo requiere dos observaciones. No se inventan valores.")); }); }
            if frame.is_none() && view.page == Page::Storage { volumes.show(ui); }
        });
    });
    widgets::help_window(ctx);
}

fn summary_text(frame: &Frame, format: Format) -> io::Result<String> {
    let mut bytes = Vec::new();
    export::write_header(&mut bytes, format)?;
    export::write_record(&mut bytes, format, frame)?;
    String::from_utf8(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid summary UTF-8"))
}

fn normalized_guide(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn guide(ui: &mut Ui) {
    // Keep the reviewed CLI text, but present it as topics rather than a terminal dump.
    let guide = normalized_guide(crate::localize::language().guide());
    ui.label(tr(
        "Choose a topic to learn what each measurement means.",
        "Escolha um assunto para entender cada medição.",
        "Elige un tema para comprender cada medición.",
    ));
    for (index, section) in guide.split("\n\n").enumerate() {
        if index < 2 {
            continue;
        }
        if index == 2 {
            for line in section.lines() {
                if let Some((heading, body)) = line.split_once(" — ") {
                    panel(ui, |ui| {
                        egui::CollapsingHeader::new(
                            RichText::new(heading.trim()).size(17.0).strong(),
                        )
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.label(body);
                        });
                    });
                } else if !line.trim().is_empty() {
                    ui.label(line);
                }
            }
        } else if section.starts_with("LAB-") {
            investigation_lab(ui, section);
        } else {
            panel(ui, |ui| {
                let mut lines = section.lines();
                if let Some(heading) = lines.next() {
                    ui.heading(heading);
                }
                for line in lines.filter(|line| !line.trim().is_empty()) {
                    if let Some((command, body)) = line
                        .split_once(" — ")
                        .filter(|(command, _)| command.starts_with("copperlid "))
                    {
                        ui.label(RichText::new(command.trim()).monospace().strong());
                        ui.label(body);
                        ui.add_space(4.0);
                    } else {
                        ui.label(line);
                    }
                }
            });
        }
    }
}

fn investigation_lab(ui: &mut Ui, section: &str) {
    let Some((heading, body)) = section.split_once('\n') else {
        ui.label(section);
        return;
    };
    let Some((initial, remainder)) = body.split_once("\n[EVIDENCE-B]\n") else {
        ui.label(section);
        return;
    };
    let Some((follow_up, debrief)) = remainder.split_once("\n[DEBRIEF]\n") else {
        ui.label(section);
        return;
    };
    panel(ui, |ui| {
        egui::CollapsingHeader::new(RichText::new(heading).size(17.0).strong())
            .default_open(false)
            .show(ui, |ui| {
                for line in initial.lines() {
                    if line.starts_with("A | ") {
                        ui.label(RichText::new(line).monospace());
                    } else {
                        ui.label(line);
                    }
                }
                ui.add_space(8.0);
                egui::CollapsingHeader::new(tr(
                    "Reveal evidence B after recording your initial assessment",
                    "Revelar evidência B após registrar sua análise inicial",
                    "Revelar evidencia B tras registrar su análisis inicial",
                ))
                .default_open(false)
                .show(ui, |ui| {
                    for line in follow_up.lines() {
                        if line.starts_with("B | ") {
                            ui.label(RichText::new(line).monospace());
                        } else {
                            ui.label(line);
                        }
                    }
                    ui.add_space(8.0);
                    egui::CollapsingHeader::new(tr(
                        "Review the model resolution after revising your decision",
                        "Conferir a resolução após revisar sua decisão",
                        "Consultar la resolución tras revisar su decisión",
                    ))
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.label(debrief);
                    });
                });
            });
    });
}

fn settings(ui: &mut Ui, ctx: &egui::Context, view: &mut View) {
    panel(ui, |ui| {
        ui.heading(tr("Appearance", "Aparência", "Apariencia"));
        ui.label(tr("Color theme", "Tema de cores", "Tema de color"));
        let old = view.dark;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut view.dark, false, tr("Light", "Claro", "Claro"));
            ui.selectable_value(&mut view.dark, true, tr("Dark", "Escuro", "Oscuro"));
        });
        if old != view.dark {
            widgets::apply_theme(ctx, view.dark);
        }
        ui.separator();
        ui.label(tr("Sidebar", "Menu lateral", "Barra lateral"));
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut view.collapsed,
                false,
                tr("Expanded", "Expandido", "Expandido"),
            );
            ui.selectable_value(
                &mut view.collapsed,
                true,
                tr("Compact", "Compacto", "Compacto"),
            );
        });
    });
    panel(ui, |ui| {
        ui.heading(tr("Language", "Idioma", "Idioma"));
        ui.label(tr(
            "Changes the interface and the educational guide.",
            "Altera a interface e o guia educacional.",
            "Cambia la interfaz y la guía educativa.",
        ));
        ui.radio_value(&mut view.language, Language::English, "English");
        ui.radio_value(
            &mut view.language,
            Language::Portuguese,
            "Português (Brasil)",
        );
        ui.radio_value(&mut view.language, Language::Spanish, "Español");
    });
    panel(ui, |ui| {
        ui.heading(tr("About", "Sobre", "Acerca de"));
        ui.label(lf!(
            "Copperlid {} · pre-alpha",
            "Copperlid {} · pré-alfa",
            "Copperlid {} · prealfa",
            env!("CARGO_PKG_VERSION")
        ));
        ui.label(tr("Preferences last for this session only. Monitoring is local, offline and read-only.", "Preferências válidas apenas nesta sessão. Monitoramento local, offline e somente leitura.", "Preferencias válidas solo durante esta sesión. Monitorización local, sin conexión y de solo lectura."));
    });
}

fn save_new_file(path: &std::path::Path, contents: &str) -> io::Result<()> {
    use std::io::Write;
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Explicit path, no overwrite. create_new also refuses existing symlinks.
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

fn export_panel(ui: &mut Ui, frame: &Frame, view: &mut View) {
    panel(ui, |ui| {
        ui.heading(tr(
            "Export displayed sample",
            "Exportar amostra exibida",
            "Exportar muestra visible",
        ));
        ui.weak(tr("Summary only: no process IDs or names, mount paths, or interface names. Values may still be sensitive. If paused, the frozen sample is exported.", "Somente resumo: sem PIDs ou nomes de processos, caminhos ou nomes de interfaces. Os valores ainda podem ser sensíveis. Em pausa, exporta a amostra congelada.", "Solo resumen: sin PID ni nombres de procesos, rutas ni nombres de interfaces. Los valores pueden ser sensibles. En pausa, exporta la muestra congelada."));
        ui.label(tr(
            "CSV — spreadsheet / JSON — structured data",
            "CSV — planilha / JSON — dados estruturados",
            "CSV — hoja de cálculo / JSON — datos estructurados",
        ));
        ui.horizontal_wrapped(|ui| {
            for (format, label) in [
                (Format::Csv, tr("Copy CSV", "Copiar CSV", "Copiar CSV")),
                (Format::Json, tr("Copy JSON", "Copiar JSON", "Copiar JSON")),
            ] {
                if ui.button(label).clicked() {
                    view.export_message = Some(match summary_text(frame, format) {
                        Ok(text) => {
                            ui.ctx().copy_text(text);
                            Ok(())
                        }
                        Err(_) => Err(()),
                    });
                }
            }
        });
        match view.export_message {
            Some(Ok(())) => {
                ui.weak(tr(
                    "Copy requested. Paste into a local file to verify.",
                    "Cópia solicitada. Cole em um arquivo local para verificar.",
                    "Copia solicitada. Pega en un archivo local para verificar.",
                ));
            }
            Some(Err(())) => {
                ui.label(tr(
                    "Could not generate summary.",
                    "Não foi possível gerar o resumo.",
                    "No se pudo generar el resumen.",
                ));
            }
            None => {}
        }
        ui.separator();
        ui.label(tr(
            "Save to a new file",
            "Salvar em um novo arquivo",
            "Guardar en un archivo nuevo",
        ));
        ui.weak(tr("Enter a full path in an existing folder. Existing files are never overwritten. A write error can leave a partial file.", "Digite o caminho completo em uma pasta existente. Arquivos existentes nunca são sobrescritos. Uma falha de gravação pode deixar um arquivo parcial.", "Introduce la ruta completa en una carpeta existente. No se sobrescriben archivos. Un error de escritura puede dejar un archivo parcial."));
        ui.add(
            egui::TextEdit::singleline(&mut view.export_path)
                .hint_text(tr(
                    "Absolute file path",
                    "Caminho absoluto do arquivo",
                    "Ruta absoluta del archivo",
                ))
                .desired_width(f32::INFINITY)
                .char_limit(4096),
        );
        ui.horizontal_wrapped(|ui| {
            for (format, label) in [
                (Format::Csv, tr("Save CSV", "Salvar CSV", "Guardar CSV")),
                (Format::Json, tr("Save JSON", "Salvar JSON", "Guardar JSON")),
            ] {
                if ui
                    .add_enabled(
                        view.save_worker.is_none() && !view.export_path.is_empty(),
                        egui::Button::new(label),
                    )
                    .clicked()
                {
                    view.save_result = None;
                    let path = std::path::PathBuf::from(&view.export_path);
                    let result = summary_text(frame, format).and_then(|text| {
                        thread::Builder::new()
                            .name("copperlid-export".into())
                            .spawn(move || save_new_file(&path, &text))
                    });
                    match result {
                        Ok(worker) => view.save_worker = Some(worker),
                        Err(error) => view.save_result = Some(Err(error.kind())),
                    }
                }
            }
        });
        if view.save_worker.is_some() {
            ui.weak(tr(
                "Writing file…",
                "Gravando arquivo…",
                "Escribiendo archivo…",
            ));
        }
        match view.save_result {
            Some(Ok(())) => {
                ui.label(tr("File saved.", "Arquivo salvo.", "Archivo guardado."));
            }
            Some(Err(error)) => {
                ui.label(lf!(
                    "Save failed: {:?}",
                    "Falha ao salvar: {:?}",
                    "Error al guardar: {:?}",
                    error
                ));
            }
            None => {}
        }
    });
}

fn memory_card(
    ui: &mut Ui,
    title: &str,
    total: Option<u64>,
    available: Option<u64>,
    explanation: &str,
) {
    let usage = CapacityUsage::from_total_available(total, available);
    metric(
        ui,
        title,
        usage.percent,
        &lf!(
            "{} used / {} total\n{} available",
            "{} usados / {} total\n{} disponíveis",
            "{} usados / {} total\n{} disponibles",
            bytes(usage.used_bytes),
            bytes(total),
            bytes(available)
        ),
        explanation,
    );
}

fn overview(ui: &mut Ui, frame: &Frame, history: &[HistoryPoint]) {
    let mem = frame.current.metrics.memory.unwrap_or_default();
    let cpu_detail = frame.current.metrics.cpu.as_ref().map_or_else(
        || {
            tr(
                "CPU topology unavailable",
                "Topologia da CPU indisponível",
                "Topología de CPU no disponible",
            )
            .into()
        },
        |c| {
            lf!(
                "{} logical CPUs observed",
                "{} CPUs lógicas observadas",
                "{} CPU lógicas observadas",
                c.logical.len()
            )
        },
    );
    if ui.available_width() >= 720.0 {
        ui.columns(3, |cols| {
            metric(
                &mut cols[0],
                tr("CPU utilization", "Utilização da CPU", "Utilización de CPU"),
                frame.cpu_percent(),
                &cpu_detail,
                widgets::cpu_help(),
            );
            memory_card(
                &mut cols[1],
                tr("Physical memory", "Memória física", "Memoria física"),
                mem.total_bytes,
                mem.available_bytes,
                widgets::ram_help(),
            );
            memory_card(
                &mut cols[2],
                "Swap",
                mem.swap_total_bytes,
                mem.swap_free_bytes,
                widgets::swap_help(),
            );
        });
    } else {
        metric(
            ui,
            tr("CPU utilization", "Utilização da CPU", "Utilización de CPU"),
            frame.cpu_percent(),
            &cpu_detail,
            widgets::cpu_help(),
        );
        memory_card(
            ui,
            tr("Physical memory", "Memória física", "Memoria física"),
            mem.total_bytes,
            mem.available_bytes,
            widgets::ram_help(),
        );
        memory_card(
            ui,
            "Swap",
            mem.swap_total_bytes,
            mem.swap_free_bytes,
            widgets::swap_help(),
        );
    }
    ui.add_space(6.0);
    let cpu_color = widgets::accent(ui);
    let ram_color = widgets::ram_color(ui);
    if ui.available_width() >= 860.0 {
        ui.columns(2, |cols| {
            chart(
                &mut cols[0],
                tr("CPU history", "Histórico de CPU", "Historial de CPU"),
                history,
                |p| p.cpu_percent,
                cpu_color,
            );
            chart(
                &mut cols[1],
                tr(
                    "Memory history",
                    "Histórico de memória",
                    "Historial de memoria",
                ),
                history,
                |p| p.ram_percent,
                ram_color,
            );
        });
    } else {
        chart(
            ui,
            tr("CPU history", "Histórico de CPU", "Historial de CPU"),
            history,
            |p| p.cpu_percent,
            cpu_color,
        );
        chart(
            ui,
            tr(
                "Memory history",
                "Histórico de memória",
                "Historial de memoria",
            ),
            history,
            |p| p.ram_percent,
            ram_color,
        );
    }
    panel(ui, |ui| {
        ui.heading(tr(
            "Process activity",
            "Atividade dos processos",
            "Actividad de procesos",
        ));
        if let Some(current) = &frame.current.processes {
            ui.weak(lf!(
                "{} visible / {} skipped",
                "{} visíveis / {} ignorados",
                "{} visibles / {} omitidos",
                current.processes.len(),
                current.skipped
            ));
            let empty = empty_snapshot(current);
            let old = frame.previous.processes.as_ref().unwrap_or(&empty);
            ui.weak(tr(
                "Top 5 sorted by CPU; RSS is resident memory.",
                "5 maiores consumos de CPU; RSS é a memória residente.",
                "5 mayores consumos de CPU; RSS es memoria residente.",
            ));
            let width = ((ui.available_width() - 66.0) / 4.0).max(90.0);
            egui::ScrollArea::horizontal()
                .id_salt("overview-processes")
                .show(ui, |ui| {
                    egui::Grid::new("overview-process-grid")
                        .striped(true)
                        .min_col_width(width)
                        .spacing([14.0, 10.0])
                        .show(ui, |ui| {
                            ui.strong(tr("Process", "Processo", "Proceso"));
                            widgets::column_help(ui, "PID", widgets::pid_help());
                            widgets::column_help(ui, "CPU", widgets::process_cpu_help());
                            widgets::column_help(
                                ui,
                                tr("Memory (RSS)", "Memória (RSS)", "Memoria (RSS)"),
                                widgets::rss_help(),
                            );
                            ui.end_row();
                            for (p, cpu) in process_view::rows(old, current, Sort::Cpu, None)
                                .into_iter()
                                .take(5)
                            {
                                ui.label(safe_text(Some(&p.name)));
                                ui.label(p.identity.pid.to_string());
                                ui.label(percent(cpu));
                                ui.label(bytes(p.resident_bytes));
                                ui.end_row();
                            }
                        });
                });
        } else {
            ui.label(tr(
                "Processes unavailable",
                "Processos indisponíveis",
                "Procesos no disponibles",
            ));
        }
    });
}

fn cpu(ui: &mut Ui, frame: &Frame, history: &[HistoryPoint]) {
    metric(
        ui,
        tr("Total CPU", "CPU total", "CPU total"),
        frame.cpu_percent(),
        tr(
            "Aggregate non-idle utilization",
            "Utilização não ociosa agregada",
            "Utilización no inactiva agregada",
        ),
        widgets::cpu_help(),
    );
    let color = widgets::accent(ui);
    chart(
        ui,
        tr("CPU history", "Histórico de CPU", "Historial de CPU"),
        history,
        |p| p.cpu_percent,
        color,
    );
    panel(ui, |ui| {
        widgets::heading_help(
            ui,
            tr(
                "Logical processors",
                "Processadores lógicos",
                "Procesadores lógicos",
            ),
            tr(
                "Each logical CPU is an execution context visible to the OS, not necessarily a physical core.",
                "Cada CPU lógica é um contexto de execução visível ao sistema, não necessariamente um núcleo físico.",
                "Cada CPU lógica es un contexto de ejecución visible al sistema, no necesariamente un núcleo físico.",
            ),
        );
        let Some(current) = &frame.current.metrics.cpu else {
            ui.label(tr("Unavailable", "Indisponível", "No disponible"));
            return;
        };
        let columns = if ui.available_width() >= 760.0 {
            4
        } else if ui.available_width() >= 360.0 {
            2
        } else {
            1
        };
        let ids: Vec<_> = current.logical.keys().copied().collect();
        for row in ids.chunks(columns) {
            ui.columns(columns, |cells| {
                for (cell, id) in cells.iter_mut().zip(row) {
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
                    cell.label(format!("CPU {id}"));
                    cell.label(RichText::new(percent(usage)).size(20.0).strong());
                    gauge(cell, usage);
                }
            });
            ui.add_space(5.0);
        }
    });
}

fn memory(ui: &mut Ui, frame: &Frame, history: &[HistoryPoint]) {
    let m = frame.current.metrics.memory.unwrap_or_default();
    let ram = widgets::ram_color(ui);
    let swap = widgets::swap_color(ui);
    let ram_panel = |ui: &mut Ui| {
        memory_card(
            ui,
            tr("Physical memory", "Memória física", "Memoria física"),
            m.total_bytes,
            m.available_bytes,
            widgets::ram_help(),
        );
        chart(
            ui,
            tr("RAM history", "Histórico de RAM", "Historial de RAM"),
            history,
            |p| p.ram_percent,
            ram,
        );
    };
    let swap_panel = |ui: &mut Ui| {
        memory_card(
            ui,
            "Swap",
            m.swap_total_bytes,
            m.swap_free_bytes,
            widgets::swap_help(),
        );
        chart(
            ui,
            tr("Swap history", "Histórico de swap", "Historial de swap"),
            history,
            |p| p.swap_percent,
            swap,
        );
    };
    if ui.available_width() >= 780.0 {
        ui.columns(2, |cols| {
            ram_panel(&mut cols[0]);
            swap_panel(&mut cols[1]);
        });
    } else {
        ram_panel(ui);
        swap_panel(ui);
    }
}

fn storage(ui: &mut Ui, frame: &Frame) {
    panel(ui, |ui| {
        widgets::heading_help(
            ui,
            tr(
                "Device activity",
                "Atividade dos dispositivos",
                "Actividad de dispositivos",
            ),
            tr(
                "Read and write rates measure bytes per second. IOPS counts operations per second; neither measures storage capacity.",
                "Leitura e escrita medem bytes por segundo. IOPS conta operações por segundo; nenhuma mede capacidade do disco.",
                "Lectura y escritura miden bytes por segundo. IOPS cuenta operaciones por segundo; ninguna mide capacidad del disco.",
            ),
        );
        ui.weak(tr(
            "Per device; physical and logical devices may overlap.",
            "Por dispositivo; dispositivos físicos e lógicos podem se sobrepor.",
            "Por dispositivo; los físicos y lógicos pueden superponerse.",
        ));
        let Some(disks) = &frame.current.metrics.disks else {
            ui.label(tr("Unavailable", "Indisponível", "No disponible"));
            return;
        };
        if disks.is_empty() {
            ui.label(tr(
                "No matching devices",
                "Nenhum dispositivo correspondente",
                "Ningún dispositivo coincide",
            ));
        }
        let width = ((ui.available_width() - 40.0) / 3.0).max(125.0);
        egui::ScrollArea::horizontal()
            .id_salt("disk-activity-table")
            .show(ui, |ui| {
                egui::Grid::new("disk-activity")
                    .striped(true)
                    .min_col_width(width)
                    .spacing([12.0, 10.0])
                    .show(ui, |ui| {
                        ui.strong(tr("Device", "Dispositivo", "Dispositivo"));
                        ui.strong(tr("Read", "Leitura", "Lectura"));
                        ui.strong(tr("Write", "Escrita", "Escritura"));
                        ui.end_row();
                        for (name, counters) in disks {
                            let rates = frame
                                .previous
                                .metrics
                                .disks
                                .as_ref()
                                .and_then(|old| old.get(name))
                                .and_then(|old| counters.rates_since(*old, frame.elapsed));
                            ui.label(RichText::new(safe_text(Some(name))).strong());
                            ui.vertical(|ui| {
                                ui.label(rate(rates.map(|r| r.read_bytes_per_sec)));
                                ui.weak(rates.map_or_else(
                                    || {
                                        tr(
                                            "IOPS unavailable",
                                            "IOPS indisponíveis",
                                            "IOPS no disponibles",
                                        )
                                        .into()
                                    },
                                    |r| format!("{:.2} IOPS", r.read_ops_per_sec),
                                ));
                            });
                            ui.vertical(|ui| {
                                ui.label(rate(rates.map(|r| r.write_bytes_per_sec)));
                                ui.weak(rates.map_or_else(
                                    || {
                                        tr(
                                            "IOPS unavailable",
                                            "IOPS indisponíveis",
                                            "IOPS no disponibles",
                                        )
                                        .into()
                                    },
                                    |r| format!("{:.2} IOPS", r.write_ops_per_sec),
                                ));
                            });
                            ui.end_row();
                        }
                    });
            });
    });
}

fn interface_visible(state: Option<&str>, show_all: bool) -> bool {
    show_all || state == Some("up")
}

fn network(ui: &mut Ui, frame: &Frame, show_all: &mut bool) {
    panel(ui, |ui| {
        widgets::heading_help(
            ui,
            tr(
                "Network interfaces",
                "Interfaces de rede",
                "Interfaces de red",
            ),
            tr(
                "Rates are measured bytes per second. Local and virtual links may overlap. Do not sum interface totals.",
                "Taxas em bytes por segundo. Interfaces locais e virtuais podem se sobrepor. Não some os totais.",
                "Tasas en bytes por segundo. Las interfaces locales y virtuales pueden superponerse. No sumes los totales.",
            ),
        );
        let Some(network) = &frame.current.metrics.network else {
            ui.label(tr("Unavailable", "Indisponível", "No disponible"));
            return;
        };
        let active = network
            .values()
            .filter(|v| v.state.as_deref() == Some("up"))
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.label(lf!(
                "{} up / {} detected",
                "{} ativas / {} detectadas",
                "{} activas / {} detectadas",
                active,
                network.len()
            ));
            ui.checkbox(
                show_all,
                tr(
                    "Show all interfaces",
                    "Mostrar todas as interfaces",
                    "Mostrar todas las interfaces",
                ),
            );
        });
        if active == 0 && !*show_all {
            ui.label(tr("No interface reports an up state. Enable Show all to inspect other states.", "Nenhuma interface informa estado ativo. Ative Mostrar todas para consultar os demais estados.", "Ninguna interfaz indica estado activo. Activa Mostrar todas para consultar otros estados."));
        }
        let mut rows: Vec<_> = network
            .iter()
            .filter(|(_, v)| interface_visible(v.state.as_deref(), *show_all))
            .collect();
        rows.sort_by_key(|(_, v)| v.state.as_deref() != Some("up"));
        let width = ((ui.available_width() - 60.0) / 4.0).max(115.0);
        egui::ScrollArea::horizontal()
            .id_salt("network-table")
            .show(ui, |ui| {
                egui::Grid::new("interfaces")
                    .striped(true)
                    .min_col_width(width)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.strong(tr("Interface", "Interface", "Interfaz"));
                        ui.strong(tr("State", "Estado", "Estado"));
                        widgets::column_help(
                            ui,
                            "RX",
                            tr(
                                "Received bytes per second; cumulative bytes below.",
                                "Bytes recebidos por segundo; abaixo, bytes acumulados.",
                                "Bytes recibidos por segundo; debajo, bytes acumulados.",
                            ),
                        );
                        widgets::column_help(
                            ui,
                            "TX",
                            tr(
                                "Transmitted bytes per second; cumulative bytes below.",
                                "Bytes transmitidos por segundo; abaixo, bytes acumulados.",
                                "Bytes transmitidos por segundo; debajo, bytes acumulados.",
                            ),
                        );
                        ui.end_row();
                        for (name, interface) in rows {
                            let rates = frame
                                .previous
                                .metrics
                                .network
                                .as_ref()
                                .and_then(|old| old.get(name))
                                .and_then(|old| interface.rates_since(old, frame.elapsed));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(safe_text(Some(name))).strong());
                                ui.weak(format!("#{}", interface.ifindex));
                            });
                            let state = match interface.state.as_deref() {
                                Some("up") => tr("Up", "Ativa", "Activa").to_owned(),
                                Some("down") => tr("Down", "Inativa", "Inactiva").to_owned(),
                                Some(value) => safe_text(Some(value)),
                                None => {
                                    tr("Unavailable", "Indisponível", "No disponible").to_owned()
                                }
                            };
                            let color = if interface.state.as_deref() == Some("up") {
                                widgets::accent(ui)
                            } else {
                                ui.visuals().text_color()
                            };
                            ui.label(RichText::new(state).color(color));
                            ui.vertical(|ui| {
                                ui.label(rate(rates.map(|r| r.rx_bytes_per_sec)));
                                ui.weak(bytes(Some(interface.rx_bytes)));
                            });
                            ui.vertical(|ui| {
                                ui.label(rate(rates.map(|r| r.tx_bytes_per_sec)));
                                ui.weak(bytes(Some(interface.tx_bytes)));
                            });
                            ui.end_row();
                        }
                    });
            });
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
            .add_enabled(
                *page > 0,
                egui::Button::new(tr("Previous", "Anterior", "Anterior")),
            )
            .clicked()
        {
            *page -= 1;
        }
        if ui
            .add_enabled(
                *page < count.saturating_sub(1) / PAGE_SIZE,
                egui::Button::new(tr("Next", "Próxima", "Siguiente")),
            )
            .clicked()
        {
            *page += 1;
        }
        ui.weak(lf!(
            "Page {} / {}  ·  {} results",
            "Página {} / {}  ·  {} resultados",
            "Página {} / {}  ·  {} resultados",
            *page + 1,
            count.div_ceil(PAGE_SIZE).max(1),
            count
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
        ui.label(tr(
            "Processes unavailable",
            "Processos indisponíveis",
            "Procesos no disponibles",
        ));
        return;
    };
    let empty = empty_snapshot(current);
    let old = frame.previous.processes.as_ref().unwrap_or(&empty);
    panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut view.query)
                        .hint_text(tr(
                            "Search name or exact PID",
                            "Buscar nome ou PID exato",
                            "Buscar nombre o PID exacto",
                        ))
                        .desired_width(220.0)
                        .char_limit(128),
                )
                .changed()
            {
                view.process_page = 0;
            }
            if ui.button(tr("Clear", "Limpar", "Limpiar")).clicked() {
                view.query.clear();
                view.process_page = 0;
            }
            let previous = view.sort;
            ui.selectable_value(&mut view.sort, Sort::Cpu, "CPU");
            ui.selectable_value(
                &mut view.sort,
                Sort::Memory,
                tr("Memory", "Memória", "Memoria"),
            );
            ui.selectable_value(&mut view.sort, Sort::Pid, "PID");
            if previous != view.sort {
                view.process_page = 0;
            }
        });
        ui.weak(lf!(
            "{} visible / {} skipped",
            "{} visíveis / {} ignorados",
            "{} visibles / {} omitidos",
            current.processes.len(),
            current.skipped
        ));
        let rows = process_view::rows(
            old,
            current,
            view.sort,
            Some(view.query.as_str()).filter(|s| !s.is_empty()),
        );
        let width = ((ui.available_width() - 65.0) / 5.0).max(85.0);
        let range = pager(ui, rows.len(), &mut view.process_page);
        egui::ScrollArea::horizontal()
            .id_salt("process-table")
            .show(ui, |ui| {
                egui::Grid::new("process-grid")
                    .striped(true)
                    .min_col_width(width)
                    .spacing([13.0, 9.0])
                    .show(ui, |ui| {
                        widgets::column_help(ui, "PID", widgets::pid_help());
                        ui.strong(tr("Name", "Nome", "Nombre"));
                        ui.strong(tr("State", "Estado", "Estado"));
                        widgets::column_help(ui, "CPU", widgets::process_cpu_help());
                        widgets::column_help(
                            ui,
                            tr("Memory (RSS)", "Memória (RSS)", "Memoria (RSS)"),
                            widgets::rss_help(),
                        );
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
            ui.weak(tr(
                "No matching processes",
                "Nenhum processo correspondente",
                "Ningún proceso coincide",
            ));
        }
    });
    if let Some(identity) = view.selected {
        panel(ui, |ui| {
            ui.heading(tr(
                "Selected process",
                "Processo selecionado",
                "Proceso seleccionado",
            ));
            if let Some(p) = selected_process(current, identity) {
                ui.label(RichText::new(safe_text(Some(&p.name))).strong());
                ui.label(lf!(
                    "PID {}  /  PPID {}  /  State {}",
                    "PID {}  /  PPID {}  /  Estado {}",
                    "PID {}  /  PPID {}  /  Estado {}",
                    p.identity.pid,
                    p.parent_pid,
                    p.state
                ));
                ui.label(lf!(
                    "Real UID: {}",
                    "UID real: {}",
                    "UID real: {}",
                    p.real_uid.map_or_else(
                        || tr("Unavailable", "Indisponível", "No disponible").into(),
                        |v| v.to_string()
                    )
                ));
                ui.label(lf!(
                    "Age: {}",
                    "Idade: {}",
                    "Antigüedad: {}",
                    p.age_seconds.map_or_else(
                        || tr("Unavailable", "Indisponível", "No disponible").into(),
                        |v| format!("{v:.1} s")
                    )
                ));
                ui.label(lf!(
                    "Start ticks: {}",
                    "Ticks iniciais: {}",
                    "Ticks iniciales: {}",
                    p.identity.start_ticks
                ));
                ui.label(format!(
                    "CPU: {}  /  RSS: {}",
                    percent(process_view::cpu_usage(p, old, current)),
                    bytes(p.resident_bytes)
                ));
            } else {
                ui.label(tr(
                    "Selected process exited, is inaccessible, or PID was reused.",
                    "O processo terminou, está inacessível ou o PID foi reutilizado.",
                    "El proceso terminó, no es accesible o se reutilizó el PID.",
                ));
            }
            if ui
                .button(tr("Clear selection", "Limpar seleção", "Limpiar selección"))
                .clicked()
            {
                view.selected = None;
            }
        });
    }
}

fn tree(ui: &mut Ui, frame: &Frame, view: &mut View) {
    let Some(current) = &frame.current.processes else {
        ui.label(tr(
            "Processes unavailable",
            "Processos indisponíveis",
            "Procesos no disponibles",
        ));
        return;
    };
    panel(ui, |ui| {
        widgets::heading_help(
            ui,
            tr(
                "Parent relationships",
                "Relações entre processos",
                "Relaciones entre procesos",
            ),
            tr(
                "PID identifies a process; PPID is its parent. The tree is best effort and not a historical event log.",
                "PID identifica um processo; PPID é o processo pai. A árvore é aproximada e não é um histórico de eventos.",
                "PID identifica un proceso; PPID es su padre. El árbol es aproximado y no es un historial de eventos.",
            ),
        );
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
            ui.weak(tr(
                "No visible processes",
                "Nenhum processo visível",
                "Ningún proceso visible",
            ));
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
    fn network_filter_never_guesses_link_state() {
        assert!(interface_visible(Some("up"), false));
        for state in [Some("down"), Some("unknown"), None] {
            assert!(!interface_visible(state, false));
            assert!(interface_visible(state, true));
        }
    }

    #[test]
    fn educational_topics_are_present_in_all_locales() {
        assert_eq!(normalized_guide("A\r\n\r\nB"), "A\n\nB");
        for language in [Language::English, Language::Portuguese, Language::Spanish] {
            let text = normalized_guide(language.guide());
            let topics = text.split("\n\n").nth(2).unwrap();
            assert_eq!(
                topics.lines().filter(|line| line.contains(" — ")).count(),
                7
            );
            assert!(
                text.split("\n\n")
                    .nth(3)
                    .unwrap()
                    .contains("copperlid export")
            );
        }
    }

    #[test]
    fn all_pages_render_headlessly_with_missing_sources() {
        let ctx = egui::Context::default();
        let mut view = View::default();
        view.accept(frame(1), Vec::new());
        let mut volumes = Volumes::default();
        for language in [Language::English, Language::Portuguese, Language::Spanish] {
            view.language = language;
            for (dark, collapsed, size) in [
                (true, false, [1320.0, 880.0]),
                (false, true, [760.0, 480.0]),
            ] {
                view.dark = dark;
                view.collapsed = collapsed;
                widgets::apply_theme(&ctx, dark);
                for page in Page::ALL {
                    view.page = page;
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(size[0], size[1]),
                        )),
                        ..Default::default()
                    };
                    let output = ctx.run(input, |ctx| draw(ctx, &mut view, &mut volumes));
                    assert!(!output.shapes.is_empty());
                }
            }
        }
    }

    #[test]
    fn file_export_refuses_relative_paths_and_existing_files() {
        assert_eq!(
            save_new_file(std::path::Path::new("relative.csv"), "x")
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        let path = std::env::temp_dir().join(format!(
            "copperlid-export-test-{}-{}.csv",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        save_new_file(&path, "first").unwrap();
        let result = save_new_file(&path, "second");
        let original = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(original, "first");
    }

    #[test]
    fn displayed_sample_exports_both_formats() {
        let frame = frame(7);
        let json = summary_text(&frame, Format::Json).unwrap();
        assert!(json.contains("\"sequence\":7"));
        assert_eq!(json.lines().count(), 1);
        let csv = summary_text(&frame, Format::Csv).unwrap();
        let lines: Vec<_> = csv.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], export::COLUMNS.join(","));
        assert_eq!(lines[1].split(',').nth(1), Some("7"));
    }
}
