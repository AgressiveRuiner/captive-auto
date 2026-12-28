//! Разбор HTML страницы портала: что на ней нажать, без сети и без браузера.

use crate::i18n::tr;
use crate::patterns::{Matcher, is_credential_hint};
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use std::fmt;
use std::sync::LazyLock;
use url::Url;

/// Общий для статического разбора и для браузера.
pub const CAPTCHA_SELECTOR: &str = concat!(
    ".g-recaptcha, .h-captcha, .cf-turnstile, [data-sitekey], ",
    "iframe[src*=\"captcha\" i], iframe[src*=\"challenges.cloudflare.com\" i], ",
    "script[src*=\"captcha\" i], script[src*=\"turnstile\" i], img[src*=\"captcha\" i], ",
    "input[name*=\"captcha\" i], input[id*=\"captcha\" i]"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Captcha,
    Credentials,
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Captcha => tr(
                "the page has a captcha",
                "на странице капча",
                "pagina conține un captcha",
            ),
            Self::Credentials => tr(
                "the portal asks for a login, password or other personal data",
                "портал просит логин, пароль или другие личные данные",
                "portalul cere un nume de utilizator, o parolă sau alte date personale",
            ),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Submission {
    pub action: Url,
    pub post: bool,
    pub fields: Vec<(String, String)>,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Blocked(Block),
    Submit(Submission),
    Follow(Url),
    NeedsBrowser(&'static str),
}

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("встроенный селектор корректен")
}

static CAPTCHA: LazyLock<Selector> = LazyLock::new(|| sel(CAPTCHA_SELECTOR));
static CONTROLS: LazyLock<Selector> = LazyLock::new(|| sel("input, button, select, textarea"));
static CHECKBOXES: LazyLock<Selector> = LazyLock::new(|| sel("input[type=\"checkbox\" i]"));
static FORMS: LazyLock<Selector> = LazyLock::new(|| sel("form"));
static LINKS: LazyLock<Selector> = LazyLock::new(|| sel("a[href]"));
static LABELS: LazyLock<Selector> = LazyLock::new(|| sel("label[for]"));
static OPTIONS: LazyLock<Selector> = LazyLock::new(|| sel("option"));
static BASE: LazyLock<Selector> = LazyLock::new(|| sel("base[href]"));
static META: LazyLock<Selector> = LazyLock::new(|| sel("meta[http-equiv=\"refresh\" i]"));

static HIDDEN_STYLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)display\s*:\s*none|visibility\s*:\s*hidden").unwrap());
static REFRESH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)^\s*(\d+)[\d.]*\s*[;,]\s*url\s*=\s*['"]?([^'"]+)"#).unwrap()
});
static JS_LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\blocation(?:\.href)?\s*(?:=|\.(?:replace|assign)\s*\()\s*["']([^"']+)["']"#)
        .unwrap()
});

fn attr<'a>(e: ElementRef<'a>, name: &str) -> &'a str {
    e.value().attr(name).unwrap_or("")
}

fn has(e: ElementRef, name: &str) -> bool {
    e.value().attr(name).is_some()
}

fn kind(e: ElementRef) -> String {
    match e.value().name() {
        "input" => match attr(e, "type").trim().to_ascii_lowercase() {
            t if t.is_empty() => "text".into(),
            t => t,
        },
        "button" => match attr(e, "type").trim().to_ascii_lowercase().as_str() {
            "button" => "button".into(),
            "reset" => "reset".into(),
            _ => "submit".into(),
        },
        other => other.into(),
    }
}

/// Текст без содержимого script/style.
fn text(e: ElementRef) -> String {
    let mut out = String::new();
    for node in e.descendants() {
        if let Node::Text(t) = node.value() {
            let code = node
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|p| matches!(p.value().name(), "script" | "style" | "noscript"));
            if !code {
                out.push_str(t);
                out.push(' ');
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn hidden(e: ElementRef) -> bool {
    std::iter::once(e)
        .chain(e.ancestors().filter_map(ElementRef::wrap))
        .any(|e| has(e, "hidden") || HIDDEN_STYLE.is_match(attr(e, "style")))
}

fn hint(e: ElementRef) -> String {
    ["id", "name", "class"].map(|a| attr(e, a)).join(" ")
}

fn button_label(e: ElementRef) -> String {
    let mut parts = vec![text(e)];
    if e.value().name() == "input" {
        parts.push(attr(e, "value").into());
    }
    parts.extend(["aria-label", "title", "alt"].map(|a| attr(e, a).to_string()));
    if let Some(img) = e.select(&sel("img[alt]")).next() {
        parts.push(attr(img, "alt").into());
    }
    // Первая непустая подпись: так title не портит точное совпадение текста.
    parts
        .into_iter()
        .find(|p| !p.trim().is_empty())
        .unwrap_or_default()
}

/// Подпись чекбокса: <label>, иначе ближайший небольшой блок с текстом.
fn checkbox_context(doc: &Html, e: ElementRef) -> String {
    let id = attr(e, "id");
    if !id.is_empty() {
        let label = doc
            .select(&LABELS)
            .find(|l| attr(*l, "for") == id)
            .map(text);
        if let Some(t) = label.filter(|t| !t.is_empty()) {
            return t;
        }
    }
    if !attr(e, "aria-label").is_empty() {
        return attr(e, "aria-label").into();
    }
    for p in e.ancestors().filter_map(ElementRef::wrap).take(3) {
        if matches!(p.value().name(), "form" | "body") && p.select(&CHECKBOXES).count() > 1 {
            break;
        }
        let t = text(p);
        if !t.is_empty() && p.select(&CHECKBOXES).count() == 1 {
            return if t.chars().count() <= 400 {
                t
            } else {
                String::new()
            };
        }
    }
    String::new()
}

fn credential_field(e: ElementRef) -> bool {
    let k = kind(e);
    if hidden(e) || has(e, "disabled") {
        return false;
    }
    if k == "password" {
        return true;
    }
    if !matches!(k.as_str(), "text" | "email" | "tel" | "number") || !attr(e, "value").is_empty() {
        return false;
    }
    let hint = format!(
        "{} {} {}",
        hint(e),
        attr(e, "placeholder"),
        attr(e, "aria-label")
    );
    matches!(k.as_str(), "email" | "tel") || has(e, "required") || is_credential_hint(&hint)
}

fn web_url(base: &Url, href: &str) -> Option<Url> {
    let u = base.join(href.trim()).ok()?;
    matches!(u.scheme(), "http" | "https").then_some(u)
}

fn base_url(doc: &Html, page: &Url) -> Url {
    doc.select(&BASE)
        .next()
        .and_then(|b| web_url(page, attr(b, "href")))
        .unwrap_or(page.clone())
}

/// `<meta refresh>` или простой `location = "..."` на странице-прокладке.
pub fn client_redirect(page: &Url, html: &str) -> Option<Url> {
    let doc = Html::parse_document(html);
    if doc.select(&CONTROLS).next().is_some() {
        return None;
    }
    let base = base_url(&doc, page);
    let meta = doc.select(&META).find_map(|m| {
        let c = REFRESH.captures(attr(m, "content"))?;
        (c[1].parse::<u32>().ok()? <= 10).then(|| web_url(&base, &c[2]))?
    });
    meta.or_else(|| {
        let interstitial = text(doc.root_element()).chars().count() < 200;
        interstitial.then(|| web_url(&base, &JS_LOCATION.captures(html)?[1]))?
    })
}

struct Form<'a> {
    el: ElementRef<'a>,
    controls: Vec<ElementRef<'a>>,
}

fn collect_forms(doc: &Html) -> Vec<Form<'_>> {
    let mut forms: Vec<Form> = doc
        .select(&FORMS)
        .map(|el| Form {
            el,
            controls: vec![],
        })
        .collect();
    let mut orphans = vec![];
    for c in doc.select(&CONTROLS) {
        let by_attr = c.value().attr("form");
        let owner = forms.iter().position(|f| match by_attr {
            Some(id) => attr(f.el, "id") == id,
            None => c.ancestors().any(|a| a.id() == f.el.id()),
        });
        match owner {
            Some(i) => forms[i].controls.push(c),
            None => orphans.push(c),
        }
    }
    // `<table><form><tr>`: парсер оставляет форму пустой, поля оказываются рядом.
    if let [only] = forms.as_mut_slice()
        && only.controls.is_empty()
    {
        only.controls = orphans;
    }
    forms
}

fn is_submit(e: ElementRef) -> bool {
    matches!(kind(e).as_str(), "submit" | "image") && !has(e, "disabled")
}

fn build(
    doc: &Html,
    base: &Url,
    form: &Form,
    submit: Option<ElementRef>,
    m: &Matcher,
) -> Option<Submission> {
    let over = |name: &str, form_attr: &str| {
        submit
            .map(|s| attr(s, name))
            .filter(|v| !v.is_empty())
            .unwrap_or(attr(form.el, form_attr))
            .trim()
            .to_string()
    };
    if over("formenctype", "enctype").eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    let action = web_url(base, &over("formaction", "action"))?;
    let post = over("formmethod", "method").eq_ignore_ascii_case("post");

    let mut fields = vec![];
    for &c in &form.controls {
        let name = attr(c, "name");
        if name.is_empty() || has(c, "disabled") {
            continue;
        }
        let value = attr(c, "value").to_string();
        let on = || {
            if has(c, "value") {
                value.clone()
            } else {
                "on".into()
            }
        };
        match kind(c).as_str() {
            "checkbox" => {
                let ctx = checkbox_context(doc, c);
                let marketing = !has(c, "required") && m.is_marketing(&ctx, &hint(c));
                let wanted = has(c, "checked") && !marketing;
                if wanted || m.is_consent(&ctx, &hint(c), has(c, "required")) {
                    fields.push((name.into(), on()));
                }
            }
            "radio" => {
                if has(c, "checked") {
                    fields.push((name.into(), on()));
                }
            }
            "submit" | "image" => {
                if submit.is_some_and(|s| s.id() == c.id()) {
                    if kind(c) == "image" {
                        fields.push((format!("{name}.x"), "1".into()));
                        fields.push((format!("{name}.y"), "1".into()));
                    } else {
                        fields.push((name.into(), value));
                    }
                }
            }
            "button" | "reset" | "file" => {}
            "select" => {
                let options: Vec<_> = c.select(&OPTIONS).collect();
                let chosen = options
                    .iter()
                    .find(|o| has(**o, "selected"))
                    .or(options.first());
                if let Some(o) = chosen {
                    let v = o
                        .value()
                        .attr("value")
                        .map_or_else(|| text(*o), str::to_string);
                    fields.push((name.into(), v));
                }
            }
            "textarea" => fields.push((name.into(), c.text().collect())),
            _ => fields.push((name.into(), value)),
        }
    }
    Some(Submission {
        action,
        post,
        fields,
    })
}

pub fn analyze(page: &Url, html: &str, m: &Matcher) -> Step {
    let doc = Html::parse_document(html);
    if doc.select(&CAPTCHA).next().is_some() {
        return Step::Blocked(Block::Captcha);
    }
    if doc.select(&CONTROLS).any(credential_field) {
        return Step::Blocked(Block::Credentials);
    }

    let base = base_url(&doc, page);
    let forms = collect_forms(&doc);
    let submits: Vec<(&Form, ElementRef)> = forms
        .iter()
        .flat_map(|f| {
            f.controls
                .iter()
                .filter(|c| is_submit(**c))
                .map(move |c| (f, *c))
        })
        .collect();

    // 1. Кнопка, узнанная по словарю.
    let mut best: Option<(u32, &Form, ElementRef)> = None;
    for &(f, s) in &submits {
        if let Some(score) = m.accept_score(&button_label(s), &hint(s))
            && best.is_none_or(|(b, ..)| score > b)
        {
            best = Some((score, f, s));
        }
    }
    let mut pick = best.map(|(_, f, s)| (f, Some(s)));

    // 2. Единственная кнопка отправки на любом языке.
    if pick.is_none()
        && let [(f, s)] = submits.as_slice()
        && !m.is_denied(&button_label(*s), &hint(*s))
    {
        pick = Some((f, Some(*s)));
    }
    // 3. Единственная форма только из hidden-полей: её страница отправляет скриптом.
    if pick.is_none()
        && let [f] = forms.as_slice()
        && !f.controls.is_empty()
        && f.controls.iter().all(|c| kind(*c) == "hidden")
    {
        pick = Some((f, None));
    }
    if let Some((f, s)) = pick {
        return match build(&doc, &base, f, s, m) {
            Some(sub) => Step::Submit(sub),
            None => Step::NeedsBrowser(tr(
                "the form cannot be sent without a browser",
                "форму нельзя отправить без браузера",
                "formularul nu poate fi trimis fără browser",
            )),
        };
    }

    // 4. Ссылка входа.
    let link = doc
        .select(&LINKS)
        .filter(|a| {
            let href = attr(*a, "href").trim().to_ascii_lowercase();
            !href.starts_with('#') && !href.starts_with("javascript:") && !hidden(*a)
        })
        .filter_map(|a| {
            let score = m.accept_score(&button_label(a), &hint(a))?;
            // Одного id/class мало, чтобы переходить по ссылке.
            (score >= 60).then_some((score, web_url(&base, attr(a, "href"))?))
        })
        .reduce(|a, b| if b.0 > a.0 { b } else { a });
    match link {
        Some((_, url)) => Step::Follow(url),
        None => Step::NeedsBrowser(tr(
            "the HTML has no suitable form or link",
            "в HTML нет подходящей формы или ссылки",
            "HTML-ul nu conține un formular sau un link potrivit",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Patterns;

    fn run(html: &str) -> Step {
        let url = Url::parse("http://portal.test/a/login?x=1").unwrap();
        analyze(&url, html, &Matcher::new(&Patterns::default()))
    }

    fn submitted(html: &str) -> Submission {
        match run(html) {
            Step::Submit(s) => s,
            other => panic!("ожидалась отправка формы, получено {other:?}"),
        }
    }

    fn names(s: &Submission) -> Vec<&str> {
        s.fields.iter().map(|(n, _)| n.as_str()).collect()
    }

    #[test]
    fn keeps_hidden_fields_and_ticks_terms_only() {
        let s = submitted(
            r#"<form method="post" action="../go">
              <input type="hidden" name="csrf" value="t0k">
              <input type="checkbox" id="t" name="tos"><label for="t">Принимаю условия</label>
              <label><input type="checkbox" name="news" value="1" checked> Получать рассылку</label>
              <button name="no" value="1">Отмена</button>
              <button name="yes" value="1">Подключиться</button></form>"#,
        );
        assert_eq!(s.action.as_str(), "http://portal.test/go");
        assert!(s.post);
        assert_eq!(
            s.fields,
            [("csrf", "t0k"), ("tos", "on"), ("yes", "1")]
                .map(|(a, b)| (a.to_string(), b.to_string()))
        );
    }

    #[test]
    fn unknown_language_uses_only_submit() {
        let s = submitted(
            r#"<form method=post><input type=checkbox name=c required><input type=submit name=s value="Csatlakozás"></form>"#,
        );
        assert_eq!(names(&s), ["c", "s"]);
        assert_eq!(s.action.as_str(), "http://portal.test/a/login?x=1");
        assert!(matches!(
            run("<form><button>Csatlakozás</button></form>"),
            Step::Submit(_)
        ));
    }

    #[test]
    fn sole_denied_button_is_not_pressed() {
        for label in ["Disconnect", "Buy 1 hour for $5", "Continue with Google"] {
            let step = run(&format!(
                "<form method=post><button>{label}</button></form>"
            ));
            assert!(matches!(step, Step::NeedsBrowser(_)), "{label}: {step:?}");
        }
    }

    #[test]
    fn captcha_and_credentials_block() {
        let accept = "<form><button>Accept</button></form>";
        for c in [
            r#"<div class="g-recaptcha"></div>"#,
            r#"<script src="https://js.hcaptcha.com/1/api.js"></script>"#,
            r#"<img src="/Captcha.php">"#,
        ] {
            assert_eq!(
                run(&format!("{c}{accept}")),
                Step::Blocked(Block::Captcha),
                "{c}"
            );
        }
        for f in [
            "<input type=password name=p>",
            "<input name=username>",
            "<input type=email name=x>",
            "<input name=q1 required>",
            r#"<input placeholder="Номер комнаты">"#,
        ] {
            assert_eq!(
                run(&format!("{f}{accept}")),
                Step::Blocked(Block::Credentials),
                "{f}"
            );
        }
        // Служебные скрытые поля (MikroTik и др.) вводить не нужно.
        assert!(matches!(
            run("<form><input type=hidden name=username value=T-1><button>OK</button></form>"),
            Step::Submit(_)
        ));
    }

    #[test]
    fn form_inside_table_and_external_controls() {
        let s = submitted(
            "<table><form method=post action=/x><tr><td><input type=hidden name=a value=1><input type=submit value=OK></td></tr></form></table>",
        );
        assert_eq!(names(&s), ["a"]);
        let s = submitted(
            "<form id=f method=post action=/x></form><input form=f type=hidden name=a><button form=f name=b>Go online</button>",
        );
        assert_eq!(names(&s), ["a", "b"]);
    }

    #[test]
    fn links_and_js_pages() {
        assert_eq!(
            run(r#"<a href="/terms">Terms</a><a href="/go?free=1">Weiter</a>"#),
            Step::Follow(Url::parse("http://portal.test/go?free=1").unwrap())
        );
        for h in [
            r##"<a href="#">Connect</a>"##,
            r#"<a href="javascript:go()">Connect</a>"#,
            "<div id=app></div><script src=app.js></script>",
            "<button onclick='go()'>Connect</button>",
        ] {
            assert!(matches!(run(h), Step::NeedsBrowser(_)), "{h}");
        }
    }

    #[test]
    fn auto_submitted_hidden_form() {
        let s = submitted(
            "<body onload='document.forms[0].submit()'><form method=post action=/n><input type=hidden name=mac value=1></form>",
        );
        assert_eq!(names(&s), ["mac"]);
    }

    #[test]
    fn client_redirects() {
        let u = Url::parse("http://portal.test/").unwrap();
        let go = |h: &str| client_redirect(&u, h).map(|u| u.path().to_string());
        assert_eq!(
            go(r#"<meta http-equiv="Refresh" content="0; URL='/p'">"#).as_deref(),
            Some("/p")
        );
        assert_eq!(
            go(r#"<script>window.location.href = "/q";</script>"#).as_deref(),
            Some("/q")
        );
        assert_eq!(
            go(r#"<script>location.replace('/r')</script>"#).as_deref(),
            Some("/r")
        );
        assert_eq!(
            go(r#"<script>location='/q'</script><form><button>OK</button></form>"#),
            None
        );
    }
}
