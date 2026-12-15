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
        Color32::from_rgb(36, 44, 52)
    } else {
        Color32::WHITE
    };
    style.visuals.override_text_color = Some(if dark {
        Color32::from_rgb(233, 237, 242)
    } else {
        Color32::from_rgb(25, 35, 40)
    });
    style.visuals.selection.bg_fill = if dark {
        Color32::from_rgb(36, 79, 63)
    } else {
        Color32::from_rgb(193, 233, 213)
    };
    style.spacing.item_spacing = vec2(10.0, 9.0);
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

pub fn metric(ui: &mut Ui, title: &str, value: Option<f64>, detail: &str) {
    panel(ui, |ui| {
        ui.weak(title);
        ui.label(RichText::new(percent(value)).size(28.0).strong());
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
) {
    panel(ui, |ui| {
        ui.label(RichText::new(name).strong().size(16.0));
        ui.weak(tr(
            "100% scale  /  measured time  /  gaps = unavailable",
            "Escala 100%  /  tempo medido  /  lacunas = indisponível",
            "Escala 100%  /  tiempo medido  /  huecos = no disponible",
        ));
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width().max(1.0), 108.0),
            egui::Sense::hover(),
        );
        let grid = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let painter = ui.painter_at(rect);
        for fraction in [0.0, 0.5, 1.0] {
            let y = rect.bottom() - rect.height() * fraction;
            painter.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0_f32, grid),
            );
        }
        let lines = segments(history, value);
        for [a, b] in &lines {
            let p = |(x, y): (f32, f32)| {
                pos2(
                    rect.left() + x * rect.width(),
                    rect.bottom() - y * rect.height(),
                )
            };
            painter.line_segment([p(*a), p(*b)], Stroke::new(2.0_f32, accent(ui)));
        }
        if lines.is_empty() {
            ui.weak(tr(
                "Waiting for consecutive valid observations",
                "Aguardando observações válidas consecutivas",
                "Esperando observaciones válidas consecutivas",
            ));
        }
        ui.weak(lf!(
            "{} retained points",
            "{} pontos retidos",
            "{} puntos retenidos",
            history.len()
        ));
    });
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
