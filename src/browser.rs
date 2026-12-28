//! Режим 2: установленный Chrome/Edge/Chromium с чистым временным профилем.

use crate::config::Config;
use crate::http::Net;
use crate::i18n::tr;
use crate::patterns::{Matcher, is_credential_hint};
use crate::portal::{Block, CAPTCHA_SELECTOR};
use crate::trf;
use anyhow::{Context, Result, anyhow, bail};
use chromiumoxide::browser::BrowserConfigBuilder;
use chromiumoxide::{Browser, BrowserConfig, Page};
use futures::StreamExt;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::time::sleep;
use tracing::{info, warn};

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct Item {
    pub kind: String,
    pub text: String,
    pub hint: String,
    pub required: bool,
    pub checked: bool,
    pub disabled: bool,
    pub in_form: bool,
    pub submit: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct Snapshot {
    pub captcha: bool,
    pub items: Vec<Item>,
    pub url: String,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Online,
    Blocked(Block),
    Failed(String),
}

impl Snapshot {
    pub fn block(&self) -> Option<Block> {
        if self.captcha {
            return Some(Block::Captcha);
        }
        self.items
            .iter()
            .filter(|i| !i.disabled)
            .any(|i| {
                i.kind == "password"
                    || i.kind == "text"
                        && (i.required || is_credential_hint(&format!("{} {}", i.hint, i.text)))
            })
            .then_some(Block::Credentials)
    }

    /// Чекбоксы, состояние которых нужно переключить.
    pub fn toggles(&self, m: &Matcher) -> Vec<usize> {
        self.each("checkbox")
            .filter(|(_, i)| {
                if i.checked {
                    !i.required && m.is_marketing(&i.text, &i.hint)
                } else {
                    m.is_consent(&i.text, &i.hint, i.required)
                }
            })
            .map(|(n, _)| n)
            .collect()
    }

    /// Кнопка согласия: сначала словарь, потом единственная кнопка формы.
    /// `clicks` хранит число уже сделанных нажатий по подписи.
    pub fn button(&self, m: &Matcher, clicks: &HashMap<String, u32>) -> Option<usize> {
        let fresh = |i: &Item| clicks.get(&i.key()).is_none_or(|n| *n < 2);
        let mut best: Option<(u32, usize)> = None;
        for (n, i) in self
            .each("button")
            .chain(self.each("link"))
            .filter(|(_, i)| fresh(i))
        {
            let Some(mut score) = m.accept_score(&i.text, &i.hint) else {
                continue;
            };
            if i.kind == "link" {
                if score < 60 {
                    continue;
                }
                score -= 20;
            }
            if i.in_form {
                score += 10;
            }
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, n));
            }
        }
        if let Some((_, n)) = best {
            return Some(n);
        }
        let sole = |it: &mut dyn Iterator<Item = (usize, &Item)>| match (it.next(), it.next()) {
            (Some((n, i)), None) if fresh(i) && !m.is_denied(&i.text, &i.hint) => Some(n),
            _ => None,
        };
        sole(&mut self.each("button").filter(|(_, i)| i.submit))
            .or_else(|| sole(&mut self.each("button").filter(|(_, i)| i.in_form)))
    }

    fn each(&self, kind: &str) -> impl Iterator<Item = (usize, &Item)> {
        self.items
            .iter()
            .enumerate()
            .filter(move |(_, i)| i.kind == kind && !i.disabled)
    }
}

impl Item {
    fn key(&self) -> String {
        format!("{}|{}|{}", self.kind, self.text, self.hint)
    }
}

pub fn find_executable(cfg: &Config) -> Option<PathBuf> {
    if let Some(p) = &cfg.browser.executable {
        return p.is_file().then(|| p.clone());
    }
    let mut list: Vec<PathBuf> = vec![];
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(root) = std::env::var_os(var) {
            for tail in [
                "Google/Chrome/Application/chrome.exe",
                "Chromium/Application/chrome.exe",
                "Microsoft/Edge/Application/msedge.exe",
            ] {
                list.push(Path::new(&root).join(tail));
            }
        }
    }
    for app in ["Google Chrome", "Chromium", "Microsoft Edge"] {
        list.push(format!("/Applications/{app}.app/Contents/MacOS/{app}").into());
    }
    list.into_iter().find(|p| p.is_file())
}

fn builder(exe: &Path, profile: &Path, headless: bool) -> BrowserConfigBuilder {
    let b = BrowserConfig::builder()
        .chrome_executable(exe)
        .user_data_dir(profile)
        .request_timeout(Duration::from_secs(15))
        // chromiumoxide сам добавляет "--" к имени флага.
        .arg("no-proxy-server")
        // Портал перехватывает только http, а Chrome иначе блокирует такую страницу.
        .disable_https_first();
    if headless {
        b.new_headless_mode()
    } else {
        b.with_head()
    }
}

pub async fn run(cfg: &Config, net: &Net, m: &Matcher) -> Result<Outcome> {
    let exe = find_executable(cfg).with_context(|| {
        tr(
            "Chrome, Edge or Chromium not found",
            "не найден Chrome, Edge или Chromium",
            "Chrome, Edge sau Chromium nu a fost găsit",
        )
    })?;
    info!(
        "{}",
        trf!(
            "starting the browser {}",
            "запускаю браузер {}",
            "pornesc browserul {}",
            exe.display()
        )
    );
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    // На macOS часы идут с шагом в микросекунду, одного времени для уникальности мало.
    static RUN: AtomicU32 = AtomicU32::new(0);
    let run = RUN.fetch_add(1, Ordering::Relaxed);
    let profile =
        std::env::temp_dir().join(format!("captive-auto-{}-{nanos}-{run}", std::process::id()));

    let conf = builder(&exe, &profile, cfg.browser.headless)
        .build()
        .map_err(|e| anyhow!(e))?;

    let (mut browser, mut handler) = Browser::launch(conf).await?;
    let events = tokio::spawn(async move { while handler.next().await.is_some() {} });

    let limit = Duration::from_secs(cfg.browser.timeout_secs);
    let result = match tokio::time::timeout(limit, drive(&browser, cfg, net, m)).await {
        Ok(r) => r,
        Err(_) => Ok(Outcome::Failed(
            tr(
                "the browser did not finish in time",
                "браузер не справился за отведённое время",
                "browserul nu a terminat la timp",
            )
            .into(),
        )),
    };

    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        let _ = browser.close().await;
        let _ = browser.wait().await;
    });
    if closed.await.is_err() {
        let _ = browser.kill().await;
    }
    events.abort();
    // Дочерние процессы Chrome отпускают файлы профиля не сразу.
    for _ in 0..10 {
        if std::fs::remove_dir_all(&profile).is_ok() || !profile.exists() {
            break;
        }
        sleep(Duration::from_millis(300)).await;
    }
    result
}

async fn snapshot(page: &Page) -> Result<Snapshot> {
    let js = include_str!("snapshot.js")
        .replace("__CAPTCHA__", &serde_json::to_string(CAPTCHA_SELECTOR)?);
    Ok(page.evaluate(js).await?.into_value()?)
}

async fn click(page: &Page, index: usize) -> Result<()> {
    let js = format!(
        "(() => {{ const e = window.__captiveAuto[{index}]; \
         if (e.target) e.target = '_self'; e.click(); return true; }})()"
    );
    page.evaluate(js).await?;
    Ok(())
}

async fn drive(browser: &Browser, cfg: &Config, net: &Net, m: &Matcher) -> Result<Outcome> {
    let page = browser.new_page("about:blank").await?;
    if let Err(e) = page.goto(cfg.probe_url.as_str()).await {
        // Ответ 204 браузер тоже считает прерванной навигацией.
        if net.is_online().await {
            return Ok(Outcome::Online);
        }
        bail!(
            "{}",
            trf!(
                "the portal page did not open: {e}",
                "страница портала не открылась: {e}",
                "pagina portalului nu s-a deschis: {e}"
            )
        );
    }

    let mut clicks: HashMap<String, u32> = HashMap::new();
    let mut idle = 0;
    // Общее время ограничено снаружи; idle ловит страницы, где нажимать нечего.
    while idle < 10 {
        sleep(Duration::from_secs(1)).await;
        if net.is_online().await {
            return Ok(Outcome::Online);
        }
        // Во время перехода между страницами evaluate может завершиться ошибкой.
        let mut snap = match snapshot(&page).await {
            Ok(s) => s,
            Err(e) => {
                warn!(
                    "{}",
                    trf!(
                        "the page is not ready yet: {e:#}",
                        "страница ещё не готова: {e:#}",
                        "pagina nu este încă gata: {e:#}"
                    )
                );
                idle += 1;
                continue;
            }
        };
        if let Some(b) = snap.block() {
            return Ok(Outcome::Blocked(b));
        }
        let toggles = snap.toggles(m);
        if !toggles.is_empty() && idle < 3 {
            for n in toggles {
                info!(
                    "{}",
                    trf!(
                        "switching the checkbox: {:?}",
                        "переключаю чекбокс: {:?}",
                        "comut caseta: {:?}",
                        snap.items[n].text
                    )
                );
                click(&page, n).await?;
            }
            // Галочка часто разблокирует кнопку.
            sleep(Duration::from_millis(500)).await;
            snap = match snapshot(&page).await {
                Ok(s) => s,
                Err(_) => continue,
            };
            if let Some(b) = snap.block() {
                return Ok(Outcome::Blocked(b));
            }
        }
        match snap.button(m, &clicks) {
            Some(n) => {
                let item = &snap.items[n];
                info!(
                    "{}",
                    trf!("clicking: {:?}", "нажимаю: {:?}", "apăs: {:?}", item.text)
                );
                *clicks.entry(item.key()).or_default() += 1;
                click(&page, n).await?;
                idle = 0;
                if net.wait_online(3).await {
                    return Ok(Outcome::Online);
                }
            }
            None => idle += 1,
        }
    }
    Ok(Outcome::Failed(
        tr(
            "no suitable button was found, or it did not work",
            "подходящая кнопка не найдена или не сработала",
            "nu s-a găsit un buton potrivit sau nu a funcționat",
        )
        .into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Patterns;

    fn item(kind: &str, text: &str) -> Item {
        Item {
            kind: kind.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    fn snap(items: Vec<Item>) -> Snapshot {
        Snapshot {
            items,
            ..Default::default()
        }
    }

    #[test]
    fn prefers_accept_button_over_links_and_refusals() {
        let m = Matcher::new(&Patterns::default());
        let s = snap(vec![
            item("link", "Continue"),
            item("button", "Decline"),
            item("button", "Aceptar"),
        ]);
        assert_eq!(s.button(&m, &HashMap::new()), Some(2));
        let used = HashMap::from([(s.items[2].key(), 2)]);
        assert_eq!(s.button(&m, &used), Some(0));
    }

    #[test]
    fn sole_form_button_and_toggles() {
        let m = Matcher::new(&Patterns::default());
        let s = snap(vec![
            Item {
                in_form: true,
                submit: true,
                ..item("button", "Csatlakozás")
            },
            Item {
                checked: true,
                ..item("checkbox", "Newsletter")
            },
            item("checkbox", "Zgadzam się na regulamin"),
            Item {
                checked: true,
                ..item("checkbox", "Terms")
            },
        ]);
        assert_eq!(s.button(&m, &HashMap::new()), Some(0));
        assert_eq!(s.toggles(&m), [1, 2]);
        let denied = snap(vec![Item {
            in_form: true,
            submit: true,
            ..item("button", "Buy")
        }]);
        assert_eq!(denied.button(&m, &HashMap::new()), None);
    }

    #[test]
    fn credentials_block() {
        assert_eq!(
            snap(vec![item("password", "")]).block(),
            Some(Block::Credentials)
        );
        assert_eq!(
            snap(vec![item("text", "Room number")]).block(),
            Some(Block::Credentials)
        );
        assert_eq!(snap(vec![item("text", "Search")]).block(), None);
    }

    /// Chrome не применяет режим «сначала HTTPS» к localhost, поэтому нужен обычный домен.
    #[tokio::test]
    async fn plain_http_portal_opens_on_public_hostname() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = [0; 4096];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    if buf[..n].starts_with(b"GET ") {
                        let _ = s
                            .write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\
                                  Content-Length: 6\r\nConnection: close\r\n\r\nportal",
                            )
                            .await;
                    }
                });
            }
        });
        let cfg: Config = toml::from_str("whitelist = []").unwrap();
        let exe = find_executable(&cfg).expect("для теста нужен Chrome или Edge");
        let profile =
            std::env::temp_dir().join(format!("captive-auto-http-test-{}", std::process::id()));
        let rules = format!("MAP portal.example.com 127.0.0.1:{port}");
        let conf = builder(&exe, &profile, true)
            .arg(("host-resolver-rules", rules.as_str()))
            .build()
            .unwrap();
        let (mut browser, mut handler) = Browser::launch(conf).await.unwrap();
        let events = tokio::spawn(async move { while handler.next().await.is_some() {} });
        let page = browser.new_page("about:blank").await.unwrap();
        let opened = page
            .goto("http://portal.example.com/")
            .await
            .map(|_| ())
            .map_err(|e| e.to_string());
        let _ = browser.close().await;
        let _ = browser.wait().await;
        events.abort();
        let _ = std::fs::remove_dir_all(&profile);
        assert_eq!(opened, Ok(()));
    }
}
