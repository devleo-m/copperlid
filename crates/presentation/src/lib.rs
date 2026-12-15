//! Shared text and structured presentation, independent of terminal or GUI libraries.
#![forbid(unsafe_code)]

use crate::locale::tr;
pub mod export;
pub mod io_view;
pub mod json_view;
pub mod locale;
pub mod process_view;
pub mod sample;

pub fn format_bytes(value: Option<u64>) -> String {
    match value {
        Some(bytes) => format!("{:.2} GiB ({bytes} bytes)", bytes as f64 / 1_073_741_824.0),
        None => tr("Unavailable", "Indisponível", "No disponible").into(),
    }
}

/// Prevent control characters in OS-provided strings from affecting the terminal.
pub fn safe_text(value: Option<&str>) -> String {
    value.map_or_else(|| tr("Unavailable", "Indisponível", "No disponible").into(), |text| {
        text.chars().map(|ch| {
            if ch.is_control() || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                '\u{fffd}'
            } else {
                ch
            }
        }).collect()
    })
}
