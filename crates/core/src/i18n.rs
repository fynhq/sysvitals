//! Static UI strings for the supported interface languages.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Zh,
    Ru,
    Es,
    Ja,
    Ko,
    Fr,
    Pt,
    De,
    Ar,
}

impl Language {
    pub const ALL: [Language; 10] = [
        Language::En,
        Language::Zh,
        Language::Ru,
        Language::Es,
        Language::Ja,
        Language::Ko,
        Language::Fr,
        Language::Pt,
        Language::De,
        Language::Ar,
    ];

    // Config values; must match the serde lowercase names and en.conf order.
    pub(crate) const CODES: [&str; 10] =
        ["en", "zh", "ru", "es", "ja", "ko", "fr", "pt", "de", "ar"];

    pub fn is_rtl(self) -> bool {
        matches!(self, Language::Ar)
    }

    pub fn label(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Zh => "中文",
            Language::Ru => "Русский",
            Language::Es => "Español",
            Language::Ja => "日本語",
            Language::Ko => "한국어",
            Language::Fr => "Français",
            Language::Pt => "Português",
            Language::De => "Deutsch",
            Language::Ar => "العربية",
        }
    }

    pub(crate) fn from_locale(tag: &str) -> Language {
        let primary = tag
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match primary.as_str() {
            "zh" => Language::Zh,
            "ru" => Language::Ru,
            "es" => Language::Es,
            "ja" => Language::Ja,
            "ko" => Language::Ko,
            "fr" => Language::Fr,
            "pt" => Language::Pt,
            "de" => Language::De,
            "ar" => Language::Ar,
            _ => Language::En,
        }
    }

    pub fn code(self) -> &'static str {
        Self::CODES[Self::ALL.iter().position(|item| *item == self).unwrap_or(0)]
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Self::ALL.iter().copied().find(|lang| lang.code() == code)
    }

    pub fn from_system() -> Language {
        sys_locale::get_locale()
            .map(|tag| Language::from_locale(&tag))
            .unwrap_or(Language::En)
    }

    fn strings(self) -> &'static HashMap<&'static str, &'static str> {
        static EN: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static ZH: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static RU: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static ES: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static JA: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static KO: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static FR: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static PT: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static DE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        static AR: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
        match self {
            Language::En => EN.get_or_init(|| parse(include_str!("../locales/en.conf"))),
            Language::Zh => ZH.get_or_init(|| parse(include_str!("../locales/zh.conf"))),
            Language::Ru => RU.get_or_init(|| parse(include_str!("../locales/ru.conf"))),
            Language::Es => ES.get_or_init(|| parse(include_str!("../locales/es.conf"))),
            Language::Ja => JA.get_or_init(|| parse(include_str!("../locales/ja.conf"))),
            Language::Ko => KO.get_or_init(|| parse(include_str!("../locales/ko.conf"))),
            Language::Fr => FR.get_or_init(|| parse(include_str!("../locales/fr.conf"))),
            Language::Pt => PT.get_or_init(|| parse(include_str!("../locales/pt.conf"))),
            Language::De => DE.get_or_init(|| parse(include_str!("../locales/de.conf"))),
            Language::Ar => AR.get_or_init(|| parse(include_str!("../locales/ar.conf"))),
        }
    }
}

pub fn t(lang: Language, key: &str) -> &str {
    lang.strings().get(key).copied().unwrap_or(key)
}

fn parse(source: &'static str) -> HashMap<&'static str, &'static str> {
    entries(source).collect()
}

fn entries(source: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    source.lines().filter_map(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let (key, value) = line.split_once('=')?;
        Some((key.trim(), value.trim()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: &str = include_str!("../locales/en.conf");

    #[test]
    fn known_keys_differ_between_locales() {
        assert_ne!(
            t(Language::En, "settings.title"),
            t(Language::Zh, "settings.title")
        );
        assert_eq!(t(Language::En, "settings.title"), "SysVitals Settings");
        assert_eq!(t(Language::Zh, "settings.title"), "SysVitals 设置");
    }

    #[test]
    fn settings_title_leads_with_the_app_name_in_every_locale() {
        for lang in Language::ALL {
            let title = t(lang, "settings.title");
            assert!(
                title.starts_with("SysVitals "),
                "{} title: {title}",
                lang.label()
            );
        }
    }

    #[test]
    fn chart_empty_state_localized() {
        assert_eq!(t(Language::En, "chart.no_data"), "No data in this range");
        assert_eq!(t(Language::Zh, "chart.no_data"), "该时间范围内暂无数据");
    }

    #[test]
    fn csv_headers_localized() {
        assert_eq!(t(Language::En, "csv.header.cpu"), "cpu_pct");
        assert_eq!(t(Language::Zh, "csv.header.cpu"), "CPU占用");
        assert_eq!(t(Language::Zh, "csv.header.timestamp"), "时间");
    }

    #[test]
    fn menu_task_viewers_localized() {
        assert_eq!(t(Language::En, "menu.task_manager"), "Task Manager");
        assert_eq!(t(Language::Zh, "menu.task_manager"), "任务管理器");
        assert_eq!(t(Language::En, "menu.activity_monitor"), "Activity Monitor");
        assert_eq!(t(Language::Zh, "menu.activity_monitor"), "活动监视器");
    }

    #[test]
    fn unknown_key_returns_key() {
        assert_eq!(t(Language::En, "does.not.exist"), "does.not.exist");
    }

    #[test]
    fn language_default() {
        assert_eq!(Language::default(), Language::En);
    }

    #[test]
    fn arabic_is_the_only_rtl_language() {
        for lang in Language::ALL {
            assert_eq!(lang.is_rtl(), lang == Language::Ar, "{}", lang.label());
        }
    }

    #[test]
    fn every_key_resolves_in_every_locale() {
        for lang in Language::ALL {
            for (key, value) in entries(EN) {
                let text = t(lang, key);
                assert_ne!(text, key, "{} is missing a value for {key}", lang.label());
                if lang == Language::En {
                    assert_eq!(text, value);
                }
            }
        }
    }

    #[test]
    fn locale_tags_map_to_supported_languages() {
        assert_eq!(Language::from_locale("en-US"), Language::En);
        assert_eq!(Language::from_locale("zh-CN"), Language::Zh);
        assert_eq!(Language::from_locale("zh-Hans-CN"), Language::Zh);
        assert_eq!(Language::from_locale("zh_TW"), Language::Zh);
        assert_eq!(Language::from_locale("ru-RU"), Language::Ru);
        assert_eq!(Language::from_locale("es-419"), Language::Es);
        assert_eq!(Language::from_locale("ja-JP"), Language::Ja);
        assert_eq!(Language::from_locale("ko-KR"), Language::Ko);
        assert_eq!(Language::from_locale("fr-FR"), Language::Fr);
        assert_eq!(Language::from_locale("pt-BR"), Language::Pt);
        assert_eq!(Language::from_locale("de-DE"), Language::De);
        assert_eq!(Language::from_locale("DE"), Language::De);
        assert_eq!(Language::from_locale("ar-EG"), Language::Ar);
        assert_eq!(Language::from_locale("ar"), Language::Ar);
        assert_eq!(Language::from_locale(""), Language::En);
        assert_eq!(Language::from_locale("C.UTF-8"), Language::En);
    }

    #[test]
    fn config_codes_match_serialized_names() {
        for lang in Language::ALL {
            let index = Language::ALL.iter().position(|item| *item == lang).unwrap();
            let value = toml::Value::try_from(lang).unwrap();
            assert_eq!(value.as_str(), Some(Language::CODES[index]));
        }
    }

    #[test]
    fn language_codes_round_trip() {
        for lang in Language::ALL {
            assert_eq!(Language::from_code(lang.code()), Some(lang));
        }
        assert_eq!(Language::from_code("ar"), Some(Language::Ar));
        assert_eq!(Language::from_code("it"), None);
        assert_eq!(Language::from_code(""), None);
    }
}
