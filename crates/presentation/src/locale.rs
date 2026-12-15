//! Explicit language selection and reviewed educational text. No network translation.

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Portuguese,
    Spanish,
}

impl Language {
    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::English),
            "pt-BR" => Some(Self::Portuguese),
            "es" => Some(Self::Spanish),
            _ => None,
        }
    }

    pub fn guide(self) -> &'static str {
        match self {
            Self::English => include_str!("guides/en.txt"),
            Self::Portuguese => include_str!("guides/pt-BR.txt"),
            Self::Spanish => include_str!("guides/es.txt"),
        }
    }
}

// Locale is scoped to the calling presentation thread; machine-readable output is unchanged.
thread_local! {
    static CURRENT: std::cell::Cell<Language> = const { std::cell::Cell::new(Language::English) };
}

pub fn language() -> Language {
    CURRENT.get()
}

pub fn tr(en: &'static str, pt: &'static str, es: &'static str) -> &'static str {
    match language() {
        Language::English => en,
        Language::Portuguese => pt,
        Language::Spanish => es,
    }
}

pub fn with_language<R>(language: Language, f: impl FnOnce() -> R) -> R {
    struct Restore(Language);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.set(self.0);
        }
    }
    let _restore = Restore(CURRENT.replace(language));
    f()
}

#[macro_export]
macro_rules! localized_format {
    ($en:literal, $pt:literal, $es:literal $(, $($args:tt)*)?) => {
        match $crate::locale::language() {
            $crate::locale::Language::English => format!($en $(, $($args)*)?),
            $crate::locale::Language::Portuguese => format!($pt $(, $($args)*)?),
            $crate::locale::Language::Spanish => format!($es $(, $($args)*)?),
        }
    };
}

#[macro_export]
macro_rules! localized_writeln {
    ($out:expr, $en:literal, $pt:literal, $es:literal $(, $($args:tt)*)?) => {
        match $crate::locale::language() {
            $crate::locale::Language::English => writeln!($out, $en $(, $($args)*)?),
            $crate::locale::Language::Portuguese => writeln!($out, $pt $(, $($args)*)?),
            $crate::locale::Language::Spanish => writeln!($out, $es $(, $($args)*)?),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_locale_restores_after_nested_calls() {
        assert_eq!(language(), Language::English);
        with_language(Language::Portuguese, || {
            assert_eq!(tr("Memory", "Memória", "Memoria"), "Memória");
            with_language(Language::Spanish, || {
                assert_eq!(language(), Language::Spanish)
            });
            assert_eq!(language(), Language::Portuguese);
        });
        assert_eq!(language(), Language::English);
    }

    #[test]
    fn supports_exact_language_codes_without_silent_fallback() {
        assert_eq!(Language::default(), Language::English);
        for code in ["en", "pt-BR", "es"] {
            assert!(Language::parse(code).is_some());
        }
        for code in ["", "fr", "pt", "EN"] {
            assert!(Language::parse(code).is_none());
        }
    }

    #[test]
    fn all_guides_cover_metrics_privacy_and_commands() {
        for lang in [Language::English, Language::Portuguese, Language::Spanish] {
            let guide = lang.guide();
            for term in [
                "CPU",
                "RAM",
                "RSS",
                "IOPS",
                "PID",
                "JSON",
                "CSV",
                "copperlid export",
                "copperlid monitor",
            ] {
                assert!(guide.contains(term), "missing {term}");
            }
        }
        assert_ne!(Language::English.guide(), Language::Portuguese.guide());
        assert_ne!(Language::Spanish.guide(), Language::Portuguese.guide());
    }

    #[test]
    fn all_guides_preserve_layout_and_lab_ids() {
        for language in [Language::English, Language::Portuguese, Language::Spanish] {
            let guide = language.guide().replace("\r\n", "\n");
            let sections: Vec<_> = guide.trim_end().split("\n\n").collect();
            assert_eq!(sections.len(), 14);
            assert_eq!(
                sections[2]
                    .lines()
                    .filter(|line| line.contains(" — "))
                    .count(),
                7
            );
            assert!(sections[3].contains("copperlid export"));
            for (index, section) in sections[5..].iter().enumerate() {
                let id = format!("LAB-{:02} — ", index + 1);
                assert!(section.starts_with(&id), "missing {id}");
                let (initial, remainder) = section.split_once("\n[EVIDENCE-B]\n").unwrap();
                let (follow_up, debrief) = remainder.split_once("\n[DEBRIEF]\n").unwrap();
                assert!(initial.lines().any(|line| line.starts_with("A | ")));
                assert!(follow_up.lines().any(|line| line.starts_with("B | ")));
                assert!(initial.lines().count() >= 4, "incomplete {id}");
                assert!(debrief.chars().count() >= 100, "short resolution {id}");
                assert!(!debrief.contains("[EVIDENCE-B]"));
            }
            for term in [
                "lscpu",
                "free -b",
                "vmstat 1 4",
                "df -B1 -l",
                "ip -s link",
                "sleep 120",
                "ps -C sleep",
                "cpu_percent=null",
                "SOC N1",
                "SCA",
            ] {
                assert!(guide.contains(term), "missing {term}");
            }
        }
    }
}
