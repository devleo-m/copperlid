//! Locale selection for the desktop presentation thread only.

use copperlid_presentation::locale::Language;
use std::cell::Cell;

thread_local! {
    static CURRENT: Cell<Language> = const { Cell::new(Language::English) };
}

pub(crate) fn language() -> Language {
    CURRENT.get()
}

pub(crate) fn tr(en: &'static str, pt: &'static str, es: &'static str) -> &'static str {
    match language() {
        Language::English => en,
        Language::Portuguese => pt,
        Language::Spanish => es,
    }
}

/// Restore the previous locale even on unwind; independent test threads stay isolated.
pub(crate) fn with_language<R>(language: Language, f: impl FnOnce() -> R) -> R {
    struct Restore(Language);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.set(self.0);
        }
    }
    let _restore = Restore(CURRENT.replace(language));
    f()
}

// Each translated format string is checked by the Rust compiler.
macro_rules! lf {
    ($en:literal, $pt:literal, $es:literal $(, $arg:expr)* $(,)?) => {
        match $crate::localize::language() {
            copperlid_presentation::locale::Language::English => format!($en $(, $arg)*),
            copperlid_presentation::locale::Language::Portuguese => format!($pt $(, $arg)*),
            copperlid_presentation::locale::Language::Spanish => format!($es $(, $arg)*),
        }
    };
}
pub(crate) use lf;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_is_scoped_and_formats_numbers() {
        assert_eq!(tr("Memory", "Memória", "Memoria"), "Memory");
        with_language(Language::Portuguese, || {
            assert_eq!(tr("Memory", "Memória", "Memoria"), "Memória");
            assert_eq!(
                lf!("{} visible", "{} visíveis", "{} visibles", 3),
                "3 visíveis"
            );
            with_language(Language::Spanish, || {
                assert_eq!(tr("Memory", "Memória", "Memoria"), "Memoria")
            });
            assert_eq!(language(), Language::Portuguese);
        });
        assert_eq!(language(), Language::English);
    }
}
