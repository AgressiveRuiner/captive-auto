//! Полный проход через поддельный портал на localhost.

use captive_auto::{
    browser,
    config::Config,
    engine::{Outcome, connect},
    portal::Block,
};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Default)]
struct State {
    online: bool,
    posts: Vec<String>,
}

/// `/generate_204` отдаёт 204 после успешного `/accept`, до этого ведёт на `/portal`.
/// `/accept` принимает запрос, если есть cookie и тело содержит все `needs`.
async fn portal(html: &'static str, needs: &'static [&'static str]) -> (Config, Arc<Mutex<State>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(State::default()));
    let shared = state.clone();
    tokio::spawn(async move {
        loop {
            let (mut sock, _) = listener.accept().await.unwrap();
            let state = shared.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let (head, body) = loop {
                    let mut chunk = [0; 4096];
                    match sock.read(&mut chunk).await {
                        Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]),
                        _ => return,
                    }
                    let text = String::from_utf8_lossy(&buf).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let len = head
                        .lines()
                        .filter_map(|l| l.split_once(": "))
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .map_or(0, |(_, v)| v.parse::<usize>().unwrap());
                    if body.len() >= len {
                        break (head.to_string(), body.to_string());
                    }
                };
                let path = head.split(' ').nth(1).unwrap().to_string();
                let reply = |status: &str, extra: &str, body: &str| {
                    format!(
                        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\n{extra}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    )
                };
                let out = {
                    let mut st = state.lock().unwrap();
                    if path == "/generate_204" {
                        if st.online {
                            "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_string()
                        } else {
                            reply(
                                "302 Found",
                                "Location: /portal\r\nSet-Cookie: sid=1; Path=/\r\n",
                                "",
                            )
                        }
                    } else if path.starts_with("/accept") {
                        st.posts.push(format!("{path} {body}"));
                        let ok = head.to_lowercase().contains("sid=1")
                            && needs.iter().all(|n| body.contains(n) || path.contains(n));
                        st.online |= ok;
                        reply("200 OK", "", if ok { "Welcome" } else { html })
                    } else if path == "/portal" {
                        reply("200 OK", "", html)
                    } else {
                        reply("404 Not Found", "", "")
                    }
                };
                let _ = sock.write_all(out.as_bytes()).await;
            });
        }
    });
    let cfg = toml::from_str(&format!(
        "whitelist = []\nprobe_url = 'http://{addr}/generate_204'\n[browser]\ntimeout_secs = 40"
    ))
    .unwrap();
    (cfg, state)
}

async fn without_browser(mut cfg: Config) -> Outcome {
    cfg.browser.enabled = false;
    connect(&cfg).await.unwrap()
}

#[tokio::test]
async fn fast_form_with_csrf_cookie_and_checkbox() {
    let (cfg, st) = portal(
        r#"<form method=post action=/accept><input type=hidden name=csrf value=t0k>
        <label><input type=checkbox name=tos value=yes> Я принимаю правила</label>
        <label><input type=checkbox name=ads value=yes> Получать рассылку</label>
        <button>Подключиться</button></form>"#,
        &["csrf=t0k", "tos=yes"],
    )
    .await;
    assert_eq!(without_browser(cfg.clone()).await, Outcome::Connected);
    assert_eq!(st.lock().unwrap().posts, ["/accept csrf=t0k&tos=yes"]);
    assert_eq!(without_browser(cfg).await, Outcome::AlreadyOnline);
}

#[tokio::test]
async fn fast_link() {
    let (cfg, _) = portal(r#"<a href="/accept?free=1">免费连接</a>"#, &["free=1"]).await;
    assert_eq!(without_browser(cfg).await, Outcome::Connected);
}

#[tokio::test]
async fn captcha_and_login_are_reported_without_any_submission() {
    for (html, block) in [
        (
            "<div class=g-recaptcha></div><form method=post action=/accept><button>OK</button></form>",
            Block::Captcha,
        ),
        (
            "<form method=post action=/accept><input name=user><input type=password name=p><button>Login</button></form>",
            Block::Credentials,
        ),
    ] {
        let (cfg, st) = portal(html, &[]).await;
        assert_eq!(connect(&cfg).await.unwrap(), Outcome::Blocked(block));
        assert!(st.lock().unwrap().posts.is_empty());
    }
}

#[tokio::test]
async fn rejected_form_is_not_repeated() {
    let (cfg, st) = portal(
        "<form method=post action=/accept><button>OK</button></form>",
        &["impossible"],
    )
    .await;
    assert!(matches!(without_browser(cfg).await, Outcome::Failed(_)));
    assert_eq!(st.lock().unwrap().posts.len(), 1);
}

const JS_PORTAL: &str = r#"<div id=app></div><script>
setTimeout(() => {
  document.getElementById('app').innerHTML = `
    <button onclick="fetch('/accept?refused')">Ablehnen</button>
    <label><input type=checkbox id=c style="opacity:0"> Ich akzeptiere die Nutzungsbedingungen</label>
    <label><input type=checkbox id=n checked> Newsletter</label>
    <button id=go disabled>Los geht’s</button>`;
  c.onchange = () => { go.disabled = !c.checked; };
  go.onclick = () => fetch('/accept', {method: 'POST', body: 'js=1&news=' + n.checked});
}, 1500);
</script>"#;

#[tokio::test]
async fn browser_js_portal() {
    let (cfg, st) = portal(JS_PORTAL, &["js=1"]).await;
    assert!(
        browser::find_executable(&cfg).is_some(),
        "для теста нужен Chrome или Edge"
    );
    assert_eq!(connect(&cfg).await.unwrap(), Outcome::Connected);
    assert_eq!(st.lock().unwrap().posts, ["/accept js=1&news=false"]);
}

#[tokio::test]
async fn browser_js_login_is_blocked() {
    let (cfg, st) = portal(
        "<div id=a></div><script>a.innerHTML='<input type=password><button>Connect</button>'</script>",
        &[],
    )
    .await;
    assert_eq!(
        connect(&cfg).await.unwrap(),
        Outcome::Blocked(Block::Credentials)
    );
    assert!(st.lock().unwrap().posts.is_empty());
}
