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

#[cfg(test)]
mod tests {
    use super::*;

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
}
