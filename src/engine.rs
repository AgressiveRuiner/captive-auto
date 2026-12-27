use crate::browser;
use crate::config::Config;
use crate::http::{Fast, Net, Probe, safe};
use crate::patterns::Matcher;
use crate::portal::Block;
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
    info!("обнаружен портал {}", safe(&page.url));

    let why = match net.run_fast(page, &m, cfg.http.max_steps).await {
        Fast::Online => return Ok(Outcome::Connected),
        Fast::Blocked(b) => return Ok(Outcome::Blocked(b)),
        Fast::NeedsBrowser(why) => why,
    };
    if !cfg.browser.enabled {
        return Ok(Outcome::Failed(format!(
            "{why}, а браузер отключён в конфиге"
        )));
    }
    info!("быстрый режим не помог ({why}), перехожу к браузеру");
    Ok(match browser::run(cfg, &net, &m).await? {
        browser::Outcome::Online => Outcome::Connected,
        browser::Outcome::Blocked(b) => Outcome::Blocked(b),
        browser::Outcome::Failed(why) => Outcome::Failed(why),
    })
}
