//! Small visual primitives shared by the desktop pages.

use crate::localize::{lf, tr};
use copperlid_engine::HistoryPoint;
use eframe::egui::{self, Color32, Frame, RichText, Stroke, Ui, pos2, vec2};

pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    let mut style = (*ctx.style()).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    style.visuals.panel_fill = if dark {
        Color32::from_rgb(16, 20, 24)
    } else {
        Color32::from_rgb(242, 245, 247)
    };
    style.visuals.window_fill = if dark {
        Color32::from_rgb(28, 36, 44)
    } else {
        Color32::WHITE
    };
    // Preserve egui's distinct normal, weak, disabled and selected foregrounds.
    style.visuals.override_text_color = None;
    style.visuals.selection.bg_fill = if dark {
        Color32::from_rgb(36, 79, 63)
    } else {
        Color32::from_rgb(193, 233, 213)
    };
    style.spacing.item_spacing = vec2(12.0, 10.0);
    style.spacing.interact_size = vec2(40.0, 30.0);
    for (kind, size) in [
        (egui::TextStyle::Body, 16.0),
        (egui::TextStyle::Button, 15.0),
        (egui::TextStyle::Small, 13.0),
        (egui::TextStyle::Heading, 21.0),
    ] {
        style
            .text_styles
            .insert(kind, egui::FontId::proportional(size));
    }
    let muted = if dark {
        Color32::from_rgb(164, 181, 194)
    } else {
        Color32::from_rgb(73, 90, 104)
    };
    style.visuals.widgets.noninteractive.fg_stroke.color = if dark {
        Color32::from_rgb(233, 237, 242)
    } else {
        Color32::from_rgb(25, 35, 40)
    };
    style.visuals.widgets.noninteractive.bg_stroke.color = muted.gamma_multiply(0.42);
    let (inactive, hover, active) = if dark {
        (
            Color32::from_rgb(36, 44, 52),
            Color32::from_rgb(47, 61, 70),
            Color32::from_rgb(34, 70, 55),
        )
    } else {
        (
            Color32::from_rgb(230, 236, 239),
            Color32::from_rgb(211, 225, 229),
            Color32::from_rgb(193, 233, 213),
        )
    };
    for (widget, color) in [
        (&mut style.visuals.widgets.inactive, inactive),
        (&mut style.visuals.widgets.hovered, hover),
        (&mut style.visuals.widgets.active, active),
    ] {
        widget.bg_fill = color;
        widget.weak_bg_fill = color;
        widget.corner_radius = egui::CornerRadius::same(8);
        widget.bg_stroke = Stroke::new(1.0_f32, muted.gamma_multiply(0.65));
        widget.fg_stroke.color = if dark {
            Color32::from_rgb(233, 237, 242)
        } else {
            Color32::from_rgb(25, 35, 40)
        };
    }
    style.spacing.button_padding = vec2(12.0, 8.0);
    ctx.set_style(style);
}

pub fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(101, 214, 163)
    } else {
        Color32::from_rgb(18, 114, 75)
    }
}

pub fn panel<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = ui.visuals().window_fill;
    let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui)
        })
        .inner
}

pub fn bytes(value: Option<u64>) -> String {
    value.map_or_else(
        || tr("Unavailable", "Indisponível", "No disponible").to_owned(),
        |value| {
            let units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
            let mut scaled = value as f64;
            let mut unit = 0;
            while scaled >= 1024.0 && unit + 1 < units.len() {
                scaled /= 1024.0;
                unit += 1;
            }
            if unit == 0 {
                format!("{value} B")
            } else {
                format!("{scaled:.2} {}", units[unit])
            }
        },
    )
}

pub fn rate(value: Option<f64>) -> String {
    value.filter(|v| v.is_finite() && *v >= 0.0).map_or_else(
        || tr("Unavailable", "Indisponível", "No disponible").into(),
        |v| {
            let mut n = v;
            let units = ["B/s", "KiB/s", "MiB/s", "GiB/s", "TiB/s", "PiB/s", "EiB/s"];
            let mut i = 0;
            while n >= 1024.0 && i + 1 < units.len() {
                n /= 1024.0;
                i += 1;
            }
            format!("{n:.2} {}", units[i])
        },
    )
}

pub fn percent(value: Option<f64>) -> String {
    value.filter(|v| v.is_finite() && *v >= 0.0).map_or_else(
        || tr("Unavailable", "Indisponível", "No disponible").into(),
        |v| format!("{v:.2}%"),
    )
}

pub fn gauge(ui: &mut Ui, value: Option<f64>) {
    if let Some(value) = value.filter(|v| v.is_finite() && (0.0..=100.0).contains(v)) {
        ui.add(
            egui::ProgressBar::new((value / 100.0) as f32)
                .fill(accent(ui))
                .desired_height(8.0),
        );
    } else {
        ui.weak(tr(
            "No valid measurement",
            "Sem medição válida",
            "Sin medición válida",
        ));
    }
}

/// Draw a real information symbol. The native button supplies pointer and keyboard input.
pub fn help(ui: &mut Ui, explanation: &str) {
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size = vec2(26.0, 26.0);
            ui.spacing_mut().button_padding = vec2(0.0, 0.0);
            ui.add_sized([26.0, 26.0], egui::Button::new("").frame(false))
        })
        .inner;
    let color = if response.hovered() || response.has_focus() {
        accent(ui)
    } else {
        ui.visuals().text_color()
    };
    let center = response.rect.center();
    let painter = ui.painter();
    painter.circle_stroke(center, 8.0, Stroke::new(1.4_f32, color));
    painter.circle_filled(center + vec2(0.0, -3.5), 1.1, color);
    painter.line_segment(
        [center + vec2(0.0, -0.5), center + vec2(0.0, 4.0)],
        Stroke::new(1.6_f32, color),
    );
    if response.clicked() {
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::new("metric-help-text"), explanation.to_owned())
        });
    }
    response.on_hover_ui(|ui| {
        ui.set_max_width(320.0);
        ui.label(explanation);
    });
}

/// One help window at a time; activating an icon never reflows the underlying page.
pub fn help_window(ctx: &egui::Context) {
    let id = egui::Id::new("metric-help-text");
    let text = ctx
        .data_mut(|data| data.get_temp::<String>(id))
        .unwrap_or_default();
    if text.is_empty() {
        return;
    }
    let mut open = true;
    egui::Window::new(tr(
        "About this metric",
        "Sobre esta métrica",
        "Sobre esta métrica",
    ))
    .id(id.with("window"))
    .open(&mut open)
    .collapsible(false)
    .default_width(380.0)
    .show(ctx, |ui| {
        ui.label(text);
    });
    if !open {
        ctx.data_mut(|data| data.insert_temp(id, String::new()));
    }
}

/// Icon-only sidebar control with a visible focus/hover target.
pub fn sidebar_toggle(ui: &mut Ui, collapsed: bool) -> bool {
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size = vec2(30.0, 30.0);
            ui.spacing_mut().button_padding = vec2(0.0, 0.0);
            ui.add_sized([30.0, 30.0], egui::Button::new("").frame(false))
        })
        .inner;
    let color = if response.hovered() || response.has_focus() {
        accent(ui)
    } else {
        ui.visuals().text_color()
    };
    let c = response.rect.center();
    let painter = ui.painter();
    let outline = egui::Rect::from_center_size(c, vec2(19.0, 16.0));
    let stroke = Stroke::new(1.5_f32, color);
    painter.rect_stroke(
        outline,
        egui::CornerRadius::same(2),
        stroke,
        egui::StrokeKind::Inside,
    );
    painter.line_segment([c + vec2(-3.0, -7.0), c + vec2(-3.0, 7.0)], stroke);
    let direction = if collapsed { 1.0 } else { -1.0 };
    let x = c.x + 3.0;
    painter.line_segment(
        [
            pos2(x - direction * 2.0, c.y - 3.0),
            pos2(x + direction * 1.0, c.y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            pos2(x + direction * 1.0, c.y),
            pos2(x - direction * 2.0, c.y + 3.0),
        ],
        stroke,
    );
    response
        .on_hover_text(if collapsed {
            tr("Expand sidebar", "Expandir menu", "Expandir menú")
        } else {
            tr("Collapse sidebar", "Recolher menu", "Contraer menú")
        })
        .clicked()
}

/// A header is one table cell, with contextual help attached to that cell.
pub fn column_help(ui: &mut Ui, label: &str, explanation: &str) {
    ui.horizontal(|ui| {
        ui.strong(label);
        help(ui, explanation);
    });
}

pub fn heading_help(ui: &mut Ui, title: &str, explanation: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(title).size(17.0).strong());
        help(ui, explanation);
    });
}

pub fn cpu_help() -> &'static str {
    tr(
        "Share of measured CPU time not idle or waiting for I/O, including steal. This is a measurement, not a health score.",
        "Parcela do tempo medido da CPU que não está ociosa nem esperando E/S, incluindo steal. Não é uma nota de saúde.",
        "Proporción del tiempo medido de CPU no inactivo ni en espera de E/S, incluyendo steal. No es una nota de salud.",
    )
}
pub fn ram_help() -> &'static str {
    tr(
        "RAM holds working data. Used = total minus available. Available is the kernel estimate of memory usable without swapping.",
        "A RAM guarda dados em uso. Usada = total menos disponível. Disponível é a estimativa do kernel de memória utilizável sem recorrer à swap.",
        "La RAM guarda datos en uso. Usada = total menos disponible. Disponible es la estimación del kernel de memoria utilizable sin recurrir a swap.",
    )
}
pub fn swap_help() -> &'static str {
    tr(
        "Swap stores memory pages outside physical RAM. High usage alone does not prove current memory pressure.",
        "A swap guarda páginas de memória fora da RAM física. Uso elevado, sozinho, não comprova pressão atual de memória.",
        "La swap guarda páginas de memoria fuera de la RAM física. Un uso alto por sí solo no demuestra presión actual de memoria.",
    )
}
pub fn pid_help() -> &'static str {
    tr(
        "Process identifier. A PID can be reused after a process exits; Copperlid also checks its start ticks.",
        "Identificador do processo. Um PID pode ser reutilizado após o término; o Copperlid também confere os ticks de início.",
        "Identificador de proceso. Un PID puede reutilizarse al terminar; Copperlid también comprueba los ticks de inicio.",
    )
}
pub fn process_cpu_help() -> &'static str {
    tr(
        "100% represents one logical CPU. A multithreaded process may exceed 100%.",
        "100% representa uma CPU lógica. Um processo com várias threads pode superar 100%.",
        "100% representa una CPU lógica. Un proceso con varios hilos puede superar el 100%.",
    )
}
pub fn rss_help() -> &'static str {
    tr(
        "Resident set size: physical memory pages currently resident for this process. It can include shared pages; do not sum RSS as exclusive memory.",
        "RSS: memória física residente do processo. Pode incluir páginas compartilhadas; não some RSS como memória exclusiva.",
        "RSS: memoria física residente del proceso. Puede incluir páginas compartidas; no sume RSS como memoria exclusiva.",
    )
}

pub fn metric(ui: &mut Ui, title: &str, value: Option<f64>, detail: &str, explanation: &str) {
    panel(ui, |ui| {
        heading_help(ui, title, explanation);
        ui.label(RichText::new(percent(value)).size(32.0).strong());
        gauge(ui, value);
        ui.label(detail);
    });
}

/// Return line segments only for adjacent valid samples. Missing points are gaps.
fn segments(
    history: &[HistoryPoint],
    value: impl Fn(&HistoryPoint) -> Option<f64>,
) -> Vec<[(f32, f32); 2]> {
    let Some(first) = history.first() else {
        return Vec::new();
    };
    let span = history.last().map_or(0.0, |p| {
        p.since_start
            .saturating_sub(first.since_start)
            .as_secs_f64()
    });
    if span <= 0.0 {
        return Vec::new();
    }
    let point = |p: &HistoryPoint| {
        let y = value(p).filter(|v| v.is_finite() && (0.0..=100.0).contains(v))?;
        let x = p
            .since_start
            .saturating_sub(first.since_start)
            .as_secs_f64()
            / span;
        Some((x as f32, (y / 100.0) as f32))
    };
    history
        .windows(2)
        .filter_map(|pair| {
            (pair[0].sequence.checked_add(1) == Some(pair[1].sequence)).then_some(())?;
            Some([point(&pair[0])?, point(&pair[1])?])
        })
        .collect()
}

pub fn chart(
    ui: &mut Ui,
    name: &str,
    history: &[HistoryPoint],
    value: impl Fn(&HistoryPoint) -> Option<f64>,
    color: Color32,
) {
    panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(name).strong().size(17.0));
            if let Some(last) = history.last() { ui.label(RichText::new(percent(value(last))).color(color).strong()); }
            help(ui, tr("The Y axis is 0–100%. Time is measured, not assumed. Missing samples leave gaps; hover to inspect the nearest observation.", "O eixo Y vai de 0 a 100%. O tempo é medido. Amostras ausentes deixam lacunas; passe o mouse para consultar a observação mais próxima.", "El eje Y va de 0 a 100%. El tiempo se mide. Las muestras ausentes dejan huecos; pasa el ratón para consultar la observación más cercana."));
        });
        let (area, response) = ui.allocate_exact_size(
            vec2(ui.available_width().max(1.0), 148.0),
            egui::Sense::hover(),
        );
        if area.width() < 85.0 {
            return;
        }
        let rect = egui::Rect::from_min_max(
            pos2(area.left() + 42.0, area.top() + 9.0),
            pos2(area.right() - 8.0, area.bottom() - 24.0),
        );
        let painter = ui.painter_at(area);
        let grid = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let text = ui.visuals().text_color();
        let font = egui::FontId::proportional(11.5);
        for fraction in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let y = rect.bottom() - rect.height() * fraction;
            painter.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0_f32, grid),
            );
            painter.text(
                pos2(rect.left() - 6.0, y),
                egui::Align2::RIGHT_CENTER,
                format!("{:.0}%", fraction * 100.0),
                font.clone(),
                text,
            );
        }
        let span = history.first().zip(history.last()).map_or(0.0, |(a, b)| {
            b.since_start.saturating_sub(a.since_start).as_secs_f64()
        });
        if span > 0.0 {
            for fraction in [0.0_f32, 0.5, 1.0] {
                let x = rect.left() + rect.width() * fraction;
                let label = if fraction == 1.0 {
                    tr("Latest", "Última", "Última").to_owned()
                } else {
                    format!("−{:.1} s", span * f64::from(1.0 - fraction))
                };
                painter.text(
                    pos2(x, rect.bottom() + 8.0),
                    if fraction == 0.0 {
                        egui::Align2::LEFT_TOP
                    } else if fraction == 1.0 {
                        egui::Align2::RIGHT_TOP
                    } else {
                        egui::Align2::CENTER_TOP
                    },
                    label,
                    font.clone(),
                    text,
                );
            }
        }
        let lines = segments(history, &value);
        for [a, b] in &lines {
            let p = |(x, y): (f32, f32)| {
                pos2(
                    rect.left() + x * rect.width(),
                    rect.bottom() - y * rect.height(),
                )
            };
            painter.line_segment([p(*a), p(*b)], Stroke::new(2.0_f32, color));
        }
        if let Some(pos) = response.hover_pos().filter(|p| rect.contains(*p))
            && let Some(first) = history.first()
            && span > 0.0
        {
            let target = f64::from((pos.x - rect.left()) / rect.width()) * span;
            let elapsed = |p: &HistoryPoint| {
                p.since_start
                    .saturating_sub(first.since_start)
                    .as_secs_f64()
            };
            if let Some(sample) = history.iter().min_by(|a, b| {
                (elapsed(a) - target)
                    .abs()
                    .total_cmp(&(elapsed(b) - target).abs())
            }) {
                let x = rect.left() + (elapsed(sample) / span) as f32 * rect.width();
                painter.line_segment(
                    [pos2(x, rect.top()), pos2(x, rect.bottom())],
                    Stroke::new(1.0_f32, text),
                );
                if let Some(v) =
                    value(sample).filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
                {
                    painter.circle_filled(
                        pos2(x, rect.bottom() - (v / 100.0) as f32 * rect.height()),
                        3.0,
                        color,
                    );
                }
                response.on_hover_text(lf!(
                    "Sample #{} | {:.1} s from latest | {}",
                    "Amostra #{} | {:.1} s antes da última | {}",
                    "Muestra #{} | {:.1} s antes de la última | {}",
                    sample.sequence,
                    span - elapsed(sample),
                    percent(value(sample))
                ));
            }
        }
        if lines.is_empty() {
            ui.weak(tr(
                "Waiting for consecutive valid observations",
                "Aguardando observações válidas consecutivas",
                "Esperando observaciones válidas consecutivas",
            ));
        }
        ui.weak(lf!(
            "{} points · {:.1} s measured",
            "{} pontos · {:.1} s medidos",
            "{} puntos · {:.1} s medidos",
            history.len(),
            span
        ));
    });
}

pub fn ram_color(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(116, 185, 255)
    } else {
        Color32::from_rgb(27, 99, 170)
    }
}
pub fn swap_color(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(224, 174, 101)
    } else {
        Color32::from_rgb(145, 84, 15)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn point(sequence: u64, value: Option<f64>) -> HistoryPoint {
        HistoryPoint {
            sequence,
            since_start: Duration::from_secs(sequence),
            cpu_percent: value,
            ram_percent: None,
            swap_percent: None,
        }
    }

    #[test]
    fn compact_units_keep_zero_distinct_from_missing() {
        assert_eq!(bytes(Some(0)), "0 B");
        assert_eq!(bytes(Some(1024)), "1.00 KiB");
        assert_eq!(bytes(None), "Unavailable");
        assert_eq!(rate(Some(0.0)), "0.00 B/s");
        assert_eq!(percent(Some(200.0)), "200.00%");
    }

    #[test]
    fn chart_does_not_bridge_missing_samples_or_sequences() {
        let history = [
            point(1, Some(0.0)),
            point(2, Some(50.0)),
            point(3, None),
            point(4, Some(10.0)),
            point(6, Some(20.0)),
        ];
        let lines = segments(&history, |p| p.cpu_percent);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0][0], (0.0, 0.0));
        assert_eq!(lines[0][1].1, 0.5);
    }
}
