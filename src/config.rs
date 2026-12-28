use crate::i18n::Language;
use crate::trf;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub whitelist: Vec<String>,
    #[serde(default = "default_probe")]
    pub probe_url: String,
    #[serde(default = "yes")]
    pub notifications: bool,
    pub log_file: Option<PathBuf>,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub http: Http,
    #[serde(default)]
    pub browser: Browser,
    #[serde(default)]
    pub patterns: Patterns,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Http {
    pub timeout_secs: u64,
    pub max_steps: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Browser {
    pub enabled: bool,
    pub headless: bool,
    pub timeout_secs: u64,
    pub executable: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Patterns {
    pub accept: Vec<String>,
    pub terms: Vec<String>,
    pub deny: Vec<String>,
}

impl Default for Http {
    fn default() -> Self {
        Self {
            timeout_secs: 10,
            max_steps: 5,
        }
    }
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            enabled: true,
            headless: true,
            timeout_secs: 60,
            executable: None,
        }
    }
}

fn default_probe() -> String {
    "http://connectivitycheck.gstatic.com/generate_204".into()
}

fn yes() -> bool {
    true
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| {
            trf!(
                "cannot read {}",
                "не удалось прочитать {}",
                "nu se poate citi {}",
                path.display()
            )
        })?;
        // Блокнот Windows может сохранить файл с BOM.
        toml::from_str(text.trim_start_matches('\u{feff}'))
            .with_context(|| trf!("error in {}", "ошибка в {}", "eroare în {}", path.display()))
    }

    /// Разрешено, только если каждая подключённая Wi-Fi сеть есть в whitelist:
    /// при двух адаптерах неизвестно, через какой из них пойдёт запрос.
    pub fn allows(&self, ssids: &[String]) -> bool {
        !ssids.is_empty() && ssids.iter().all(|s| self.whitelist.contains(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_config_parses_and_allows_nothing() {
        let c: Config = toml::from_str(include_str!("../config.toml")).unwrap();
        assert!(!c.allows(&["Any".into()]));
        assert_eq!(c.language, Language::Auto);
        for text in [
            include_str!("../config.ru.toml"),
            include_str!("../config.ro.toml"),
        ] {
            let translated: Config = toml::from_str(text).unwrap();
            assert_eq!(format!("{translated:?}"), format!("{c:?}"));
        }
    }

    #[test]
    fn whitelist_is_exact_and_covers_every_adapter() {
        let c: Config = toml::from_str("whitelist = ['Cafe']").unwrap();
        assert!(c.allows(&["Cafe".into()]));
        assert!(!c.allows(&["cafe".into()]));
        assert!(!c.allows(&["Cafe".into(), "Other".into()]));
        assert!(!c.allows(&[]));
    }

    #[test]
    fn typo_in_config_is_an_error() {
        assert!(toml::from_str::<Config>("whitelist = []\nwhitelst = []").is_err());
        assert!(toml::from_str::<Config>("whitelist = []\nlanguage = 'de'").is_err());
    }
}
