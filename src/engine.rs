use crate::browser;
use crate::config::Config;
use crate::http::{Fast, Net, Probe, safe};
use crate::patterns::Matcher;
use crate::portal::Block;
use crate::trf;
use anyhow::Result;
use tracing::info;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    AlreadyOnline,
    /// Портал пройден, 204 получен.
    Connected,
    /// Нужен человек: капча или ввод данных.
    Blocked(Block),
    Failed(String),
}

/// Whitelist проверяет вызывающий код, до любых сетевых запросов.
pub async fn connect(cfg: &Config) -> Result<Outcome> {
    let net = Net::new(cfg)?;
    let m = Matcher::new(&cfg.patterns);
    let page = match net.probe().await? {
        Probe::Online => return Ok(Outcome::AlreadyOnline),
        Probe::Captive(p) => p,
    };
    info!(
        "{}",
        trf!(
            "portal found: {}",
            "обнаружен портал {}",
            "portal găsit: {}",
            safe(&page.url)
        )
    );

    let why = match net.run_fast(page, &m, cfg.http.max_steps).await {
        Fast::Online => return Ok(Outcome::Connected),
        Fast::Blocked(b) => return Ok(Outcome::Blocked(b)),
        Fast::NeedsBrowser(why) => why,
    };
    if !cfg.browser.enabled {
        return Ok(Outcome::Failed(trf!(
            "{why}, and the browser is disabled in the config",
            "{why}, а браузер отключён в конфиге",
            "{why}, iar browserul este dezactivat în configurație"
        )));
    }
    info!(
        "{}",
        trf!(
            "fast mode did not help ({why}), switching to the browser",
            "быстрый режим не помог ({why}), перехожу к браузеру",
            "modul rapid nu a ajutat ({why}), trec la browser"
        )
    );
    Ok(match browser::run(cfg, &net, &m).await? {
        browser::Outcome::Online => Outcome::Connected,
        browser::Outcome::Blocked(b) => Outcome::Blocked(b),
        browser::Outcome::Failed(why) => Outcome::Failed(why),
    })
}
