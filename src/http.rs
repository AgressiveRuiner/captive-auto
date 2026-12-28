//! Режим 1: без браузера.

use crate::config::Config;
use crate::i18n::tr;
use crate::patterns::Matcher;
use crate::portal::{self, Block, Step, Submission};
use crate::trf;
use anyhow::{Context, Result, bail};
use reqwest::header::{CACHE_CONTROL, CONTENT_TYPE, LOCATION, REFERER};
use reqwest::{Client, Response, StatusCode, redirect};
use std::collections::HashSet;
use std::time::Duration;
use tracing::{info, warn};
use url::Url;

const MAX_BODY: usize = 2 * 1024 * 1024;
const MAX_REDIRECTS: usize = 10;
// Часть порталов отдаёт страницу только «браузерам».
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub struct Page {
    pub url: Url,
    pub html: String,
}

pub enum Probe {
    Online,
    Captive(Page),
}

#[derive(Debug, PartialEq)]
pub enum Fast {
    Online,
    Blocked(Block),
    NeedsBrowser(String),
}

pub struct Net {
    client: Client,
    probe_url: Url,
}

/// Адрес для лога: в query порталы передают MAC и токены.
pub fn safe(u: &Url) -> String {
    format!(
        "{}://{}{}",
        u.scheme(),
        u.host_str().unwrap_or(""),
        u.path()
    )
}

fn decode(content_type: &str, body: &[u8]) -> String {
    let head = String::from_utf8_lossy(&body[..body.len().min(1024)]).to_ascii_lowercase();
    let charset = |s: &str| {
        let v = s.split_once("charset=")?.1.trim_start_matches(['"', '\'']);
        let end = v.find(|c: char| !(c.is_ascii_alphanumeric() || "-_".contains(c)));
        encoding_rs::Encoding::for_label(&v.as_bytes()[..end.unwrap_or(v.len())])
    };
    let enc = charset(&content_type.to_ascii_lowercase())
        .or_else(|| charset(&head))
        .unwrap_or(encoding_rs::UTF_8);
    enc.decode(body).0.into_owned()
}

impl Net {
    pub fn new(cfg: &Config) -> Result<Self> {
        let probe_url = Url::parse(&cfg.probe_url).context("probe_url")?;
        if probe_url.scheme() != "http" {
            bail!(
                "{}",
                tr(
                    "probe_url must start with http://: a portal cannot intercept https",
                    "probe_url должен начинаться с http://: https портал перехватить не может",
                    "probe_url trebuie să înceapă cu http://: portalul nu poate intercepta https"
                )
            );
        }
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .cookie_store(true)
            .no_proxy()
            .timeout(Duration::from_secs(cfg.http.timeout_secs))
            .user_agent(USER_AGENT)
            .build()?;
        Ok(Self { client, probe_url })
    }

    async fn get(&self, url: Url) -> Result<Response> {
        let r = self
            .client
            .get(url)
            .header(CACHE_CONTROL, "no-cache")
            .send()
            .await;
        Ok(r.map_err(reqwest::Error::without_url)?)
    }

    pub async fn is_online(&self) -> bool {
        self.get(self.probe_url.clone())
            .await
            .is_ok_and(|r| r.status() == StatusCode::NO_CONTENT)
    }

    /// Порталу нужно время, чтобы открыть доступ.
    pub async fn wait_online(&self, tries: u32) -> bool {
        for i in 0..tries {
            if i > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            if self.is_online().await {
                return true;
            }
        }
        false
    }

    pub async fn probe(&self) -> Result<Probe> {
        let r = self.get(self.probe_url.clone()).await?;
        let status = r.status();
        if status == StatusCode::NO_CONTENT {
            return Ok(Probe::Online);
        }
        if status.is_server_error() && status != StatusCode::NETWORK_AUTHENTICATION_REQUIRED {
            bail!(
                "{}",
                trf!(
                    "the check server answered {status}",
                    "сервер проверки ответил {status}",
                    "serverul de verificare a răspuns {status}"
                )
            );
        }
        Ok(Probe::Captive(self.follow(r).await?))
    }

    /// Редиректы HTTP, meta refresh и простой JS. Всегда GET, как в браузере после 302/303.
    async fn follow(&self, mut r: Response) -> Result<Page> {
        for _ in 0..MAX_REDIRECTS {
            let url = r.url().clone();
            let next = if r.status().is_redirection() {
                let loc = r.headers().get(LOCATION).with_context(|| {
                    tr(
                        "redirect without Location",
                        "редирект без Location",
                        "redirecționare fără Location",
                    )
                })?;
                let u = url.join(&String::from_utf8_lossy(loc.as_bytes()))?;
                if !matches!(u.scheme(), "http" | "https") {
                    bail!(
                        "{}",
                        trf!(
                            "redirect to an unsupported scheme {}",
                            "редирект на неподдерживаемую схему {}",
                            "redirecționare către o schemă neacceptată {}",
                            u.scheme()
                        )
                    );
                }
                u
            } else {
                let html = read(r).await?;
                match portal::client_redirect(&url, &html) {
                    Some(u) if u != url => u,
                    _ => return Ok(Page { url, html }),
                }
            };
            r = self.get(next).await?;
        }
        bail!(
            "{}",
            tr(
                "too many redirects",
                "слишком много редиректов",
                "prea multe redirecționări"
            )
        )
    }

    async fn submit(&self, from: &Url, s: &Submission) -> Result<Page> {
        let mut referer = from.clone();
        referer.set_fragment(None);
        let _ = referer.set_username("");
        let _ = referer.set_password(None);
        let req = if s.post {
            self.client.post(s.action.clone()).form(&s.fields)
        } else {
            let mut u = s.action.clone();
            u.query_pairs_mut().clear().extend_pairs(&s.fields);
            self.client.get(u)
        };
        let r = req
            .header(REFERER, referer.as_str())
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        self.follow(r).await
    }

    pub async fn run_fast(&self, mut page: Page, m: &Matcher, max_steps: usize) -> Fast {
        let mut seen = HashSet::new();
        for _ in 0..max_steps {
            let step = portal::analyze(&page.url, &page.html, m);
            let next = match step {
                Step::Blocked(b) => return Fast::Blocked(b),
                Step::NeedsBrowser(why) => return Fast::NeedsBrowser(why.into()),
                Step::Submit(s) => {
                    if !seen.insert(s.clone()) {
                        return Fast::NeedsBrowser(
                            tr(
                                "the portal showed the same form again",
                                "портал снова показал ту же форму",
                                "portalul a afișat din nou același formular",
                            )
                            .into(),
                        );
                    }
                    let names: Vec<_> = s.fields.iter().map(|(n, _)| n.as_str()).collect();
                    let method = if s.post { "POST" } else { "GET" };
                    info!(
                        "{}",
                        trf!(
                            "{method} {} fields: {names:?}",
                            "{method} {} поля: {names:?}",
                            "{method} {} câmpuri: {names:?}",
                            safe(&s.action)
                        )
                    );
                    self.submit(&page.url, &s).await
                }
                Step::Follow(u) => {
                    let s = Submission {
                        action: u.clone(),
                        post: false,
                        fields: vec![],
                    };
                    if !seen.insert(s) {
                        return Fast::NeedsBrowser(
                            tr(
                                "the portal showed the same link again",
                                "портал снова показал ту же ссылку",
                                "portalul a afișat din nou același link",
                            )
                            .into(),
                        );
                    }
                    info!(
                        "{}",
                        trf!(
                            "following the link {}",
                            "переход по ссылке {}",
                            "urmez linkul {}",
                            safe(&u)
                        )
                    );
                    match self.get(u).await {
                        Ok(r) => self.follow(r).await,
                        Err(e) => Err(e),
                    }
                }
            };
            // Ошибка ответа не означает отказ: портал часто рвёт соединение, открыв доступ.
            if self.wait_online(3).await {
                return Fast::Online;
            }
            match next {
                Ok(p) => page = p,
                Err(e) => {
                    warn!(
                        "{}",
                        trf!(
                            "step failed: {e:#}",
                            "шаг не удался: {e:#}",
                            "pasul a eșuat: {e:#}"
                        )
                    );
                    return Fast::NeedsBrowser(
                        tr(
                            "the request to the portal failed",
                            "запрос к порталу не удался",
                            "cererea către portal a eșuat",
                        )
                        .into(),
                    );
                }
            }
        }
        Fast::NeedsBrowser(tr("too many steps", "превышено число шагов", "prea mulți pași").into())
    }
}

async fn read(mut r: Response) -> Result<String> {
    let ct = r
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let mut body = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(reqwest::Error::without_url)? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BODY {
            bail!(
                "{}",
                tr(
                    "the portal page is larger than 2 MB",
                    "страница портала больше 2 МБ",
                    "pagina portalului depășește 2 MB"
                )
            );
        }
    }
    Ok(decode(&ct, &body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_charset_from_meta_and_header() {
        let (cp1251, ..) = encoding_rs::WINDOWS_1251.encode("Войти");
        let mut body = b"<meta charset=\"windows-1251\">".to_vec();
        body.extend_from_slice(&cp1251);
        assert!(decode("text/html", &body).ends_with("Войти"));
        assert_eq!(decode("text/html; charset=windows-1251", &cp1251), "Войти");
    }

    #[test]
    fn log_url_has_no_query() {
        let u = Url::parse("http://p.test/a?mac=00:11#x").unwrap();
        assert_eq!(safe(&u), "http://p.test/a");
    }
}
