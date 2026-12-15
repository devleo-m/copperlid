//! Cached raster derivatives of the approved Copperlid SVGs and original line icons.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions, Ui, vec2};

const LOGO_DARK: &[u8] = include_bytes!("../assets/logo-dark.rgba");
const LOGO_LIGHT: &[u8] = include_bytes!("../assets/logo-light.rgba");
const SYMBOL_DARK: &[u8] = include_bytes!("../assets/symbol-dark.rgba");
const SYMBOL_LIGHT: &[u8] = include_bytes!("../assets/symbol-light.rgba");
const ICONS: &[u8] = include_bytes!("../assets/navigation.rgba");
const CELL: usize = 48 * 48 * 4;

pub fn window_icon() -> egui::IconData {
    egui::IconData {
        rgba: SYMBOL_DARK.to_vec(),
        width: 96,
        height: 96,
    }
}

pub struct Brand {
    logos: [TextureHandle; 2],
    symbols: [TextureHandle; 2],
    icons: Vec<TextureHandle>,
}

impl Brand {
    pub fn new(ctx: &egui::Context) -> Self {
        let load = |name: &str, size: [usize; 2], data: &[u8]| {
            ctx.load_texture(
                name,
                ColorImage::from_rgba_unmultiplied(size, data),
                TextureOptions::LINEAR,
            )
        };
        Self {
            logos: [
                load("logo-light", [540, 160], LOGO_LIGHT),
                load("logo-dark", [540, 160], LOGO_DARK),
            ],
            symbols: [
                load("symbol-light", [96, 96], SYMBOL_LIGHT),
                load("symbol-dark", [96, 96], SYMBOL_DARK),
            ],
            icons: ICONS
                .as_chunks::<CELL>()
                .0
                .iter()
                .enumerate()
                .map(|(i, data)| load(&format!("nav-icon-{i}"), [48, 48], data))
                .collect(),
        }
    }

    pub fn show(&self, ui: &mut Ui, collapsed: bool, dark: bool) {
        let theme = if dark { 1 } else { 0 };
        let (id, size) = if collapsed {
            (self.symbols[theme].id(), vec2(36.0, 36.0))
        } else {
            let width = ui.available_width().clamp(1.0, 168.0);
            (self.logos[theme].id(), vec2(width, width * 160.0 / 540.0))
        };
        ui.image((id, size)).on_hover_text("Copperlid");
    }

    pub fn navigation(
        &self,
        ui: &mut Ui,
        index: usize,
        name: &str,
        selected: bool,
        collapsed: bool,
    ) -> bool {
        let tint = if selected {
            crate::widgets::accent(ui)
        } else {
            ui.visuals().text_color()
        };
        let image = egui::Image::new((self.icons[index].id(), vec2(20.0, 20.0))).tint(tint);
        let text = if collapsed { "" } else { name };
        let button = egui::Button::image_and_text(image, egui::RichText::new(text).color(tint))
            .selected(selected)
            .min_size(vec2(ui.available_width(), 40.0));
        // Native button retains keyboard focus and click semantics. The visible label is
        // supplemented by a tooltip in compact mode.
        ui.scope(|ui| {
            let inactive = &mut ui.visuals_mut().widgets.inactive;
            inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
            inactive.bg_fill = egui::Color32::TRANSPARENT;
            inactive.bg_stroke = egui::Stroke::NONE;
            ui.add(button).on_hover_text(name).clicked()
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raster_dimensions_and_icon_count_are_exact() {
        assert_eq!(LOGO_DARK.len(), 540 * 160 * 4);
        assert_eq!(LOGO_LIGHT.len(), LOGO_DARK.len());
        assert_eq!(SYMBOL_DARK.len(), 96 * 96 * 4);
        assert_eq!(SYMBOL_LIGHT.len(), SYMBOL_DARK.len());
        assert_eq!(ICONS.len(), 9 * CELL);
        assert_eq!(window_icon().rgba.len(), SYMBOL_DARK.len());
    }
}
