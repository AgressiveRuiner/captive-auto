//! Язык сообщений: английский, русский или румынский.

use serde::Deserialize;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// Значение `language` в config.toml.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Язык системы; если это не русский и не румынский, английский.
    #[default]
    Auto,
    En,
    Ru,
    Ro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    En,
    Ru,
    Ro,
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

fn from_locale(locale: &str) -> Lang {
    match locale.split(['-', '_']).next() {
        Some("ru") => Lang::Ru,
        Some("ro") => Lang::Ro,
        _ => Lang::En,
    }
}

pub fn set(language: Language) {
    let lang = match language {
        Language::Auto => from_locale(&sys_locale::get_locale().unwrap_or_default()),
        Language::En => Lang::En,
        Language::Ru => Lang::Ru,
        Language::Ro => Lang::Ro,
    };
    CURRENT.store(lang as u8, Relaxed);
}

pub fn lang() -> Lang {
    match CURRENT.load(Relaxed) {
        1 => Lang::Ru,
        2 => Lang::Ro,
        _ => Lang::En,
    }
}

/// Строка на текущем языке.
pub fn tr(en: &'static str, ru: &'static str, ro: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::Ru => ru,
        Lang::Ro => ro,
    }
}

/// Как [`tr`], но с подстановками: `trf!("no {x}", "нет {x}", "fără {x}")`.
#[macro_export]
macro_rules! trf {
    ($en:literal, $ru:literal, $ro:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
            $crate::i18n::Lang::Ru => format!($ru $(, $arg)*),
            $crate::i18n::Lang::Ro => format!($ro $(, $arg)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_language_is_recognized() {
        for (locale, lang) in [
            ("ru-RU", Lang::Ru),
            ("ru", Lang::Ru),
            ("ro-MD", Lang::Ro),
            ("ro_RO.UTF-8", Lang::Ro),
            ("en-US", Lang::En),
            ("uk-UA", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(from_locale(locale), lang, "{locale}");
        }
    }
}
