use anyhow::{Context, Result, bail};
use captive_auto::i18n::{self, Language, tr};
use captive_auto::{config::Config, engine, engine::Outcome, notify, ssid, trf};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, fmt::time::ChronoLocal, prelude::*};

const HELP_EN: &str = "\
captive-auto: gets through free Wi-Fi pages on networks from the whitelist

  captive-auto [run]     check the network and get through the portal
  captive-auto status    show the network and whether it is allowed, sending nothing

  --config <file>        config.toml next to the program by default

Exit code: 0 online or the network is not in the whitelist, 1 error, 2 needs a human";

const HELP_RU: &str = "\
captive-auto: автоподтверждение бесплатных Wi-Fi из whitelist

  captive-auto [run]     проверить сеть и пройти портал
  captive-auto status    показать сеть и разрешена ли она, ничего не отправляя

  --config <файл>        по умолчанию config.toml рядом с программой

Код выхода: 0 интернет есть или сеть не в whitelist, 1 ошибка, 2 нужен человек";

const HELP_RO: &str = "\
captive-auto: trece de paginile Wi-Fi gratuite în rețelele din whitelist

  captive-auto [run]     verifică rețeaua și trece de portal
  captive-auto status    arată rețeaua și dacă este permisă, fără să trimită nimic

  --config <fișier>      implicit config.toml de lângă program

Cod de ieșire: 0 există internet sau rețeaua nu este în whitelist, 1 eroare, 2 este nevoie de om";

fn help() -> &'static str {
    tr(HELP_EN, HELP_RU, HELP_RO)
}

enum Command {
    Run,
    Status,
    Help,
}

fn parse_args() -> Result<(Command, PathBuf)> {
    let mut command = Command::Run;
    let mut config = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("run") => command = Command::Run,
            Some("status") => command = Command::Status,
            Some("help" | "-h" | "--help") => command = Command::Help,
            Some("--config") => {
                config = Some(args.next().with_context(|| {
                    tr(
                        "--config needs a path",
                        "после --config нужен путь",
                        "--config are nevoie de o cale",
                    )
                })?)
            }
            _ => bail!(
                "{}\n\n{}",
                trf!(
                    "unknown argument {a:?}",
                    "неизвестный аргумент {a:?}",
                    "argument necunoscut {a:?}"
                ),
                help()
            ),
        }
    }
    let config = match config {
        Some(c) => c.into(),
        None => std::env::current_exe()?.with_file_name("config.toml"),
    };
    Ok((command, config))
}

fn init_log(path: &Path) -> Result<()> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > 1024 * 1024) {
        let _ = std::fs::rename(path, path.with_extension("log.old"));
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| {
            trf!(
                "cannot open the log {}",
                "не удалось открыть лог {}",
                "nu se poate deschide jurnalul {}",
                path.display()
            )
        })?;
    let time = || ChronoLocal::new("%Y-%m-%d %H:%M:%S".into());
    // Чужие крейты только с предупреждений: chromiumoxide очень многословен.
    let filter = tracing_subscriber::filter::Targets::new()
        .with_target("captive_auto", tracing::Level::INFO)
        .with_target("chromiumoxide", tracing::level_filters::LevelFilter::OFF)
        .with_default(tracing::Level::WARN);
    tracing_subscriber::registry()
        .with(filter)
        .with(
            fmt::layer()
                .with_timer(time())
                .with_target(false)
                .with_writer(std::io::stderr),
        )
        .with(
            fmt::layer()
                .with_timer(time())
                .with_target(false)
                .with_ansi(false)
                .with_writer(Mutex::new(file)),
        )
        .init();
    Ok(())
}

fn no_wifi() -> &'static str {
    tr(
        "Wi-Fi is not connected",
        "Wi-Fi не подключён",
        "Wi-Fi nu este conectat",
    )
}

async fn status(cfg: &Config) -> Result<ExitCode> {
    let ssids = ssid::current().await?;
    if ssids.is_empty() {
        println!("{}", no_wifi());
    }
    for s in &ssids {
        let verdict = if cfg.whitelist.contains(s) {
            tr("in the whitelist", "в whitelist", "în whitelist")
        } else {
            tr(
                "not in the whitelist",
                "не в whitelist",
                "nu este în whitelist",
            )
        };
        println!("{s}: {verdict}");
    }
    Ok(ExitCode::SUCCESS)
}

async fn run(cfg: &Config, state: &Path) -> Result<ExitCode> {
    let ssids = ssid::current().await?;
    let name = ssids.join(", ");
    if !cfg.allows(&ssids) {
        info!(
            "{}: {}",
            tr("skipped", "пропуск", "omis"),
            if name.is_empty() { no_wifi() } else { &name }
        );
        return Ok(ExitCode::SUCCESS);
    }
    let alert = |text: &str| {
        if cfg.notifications && notify::should_notify(state, &format!("{name}|{text}")) {
            notify::show(&format!("Wi-Fi {name}"), text);
        }
    };
    let code = match engine::connect(cfg).await? {
        Outcome::AlreadyOnline => {
            info!(
                "{}",
                trf!(
                    "{name}: already online",
                    "{name}: интернет уже есть",
                    "{name}: există deja internet"
                )
            );
            let _ = std::fs::remove_file(state);
            0
        }
        Outcome::Connected => {
            info!(
                "{}",
                trf!(
                    "{name}: portal passed, online",
                    "{name}: портал пройден, интернет есть",
                    "{name}: portal trecut, există internet"
                )
            );
            let _ = std::fs::remove_file(state);
            0
        }
        Outcome::Blocked(b) => {
            warn!(
                "{}",
                trf!(
                    "{name}: {b}, not going through automatically",
                    "{name}: {b}, автоматически не прохожу",
                    "{name}: {b}, nu trec automat"
                )
            );
            alert(&trf!(
                "Sign in by hand: {b}",
                "Войдите вручную: {b}",
                "Conectați-vă manual: {b}"
            ));
            2
        }
        Outcome::Failed(why) => {
            error!(
                "{}",
                trf!(
                    "{name}: portal not passed: {why}",
                    "{name}: портал не пройден: {why}",
                    "{name}: portalul nu a fost trecut: {why}"
                )
            );
            alert(tr(
                "Could not get through the portal automatically, open it in a browser",
                "Портал не удалось пройти автоматически, откройте его в браузере",
                "Portalul nu a putut fi trecut automat, deschideți-l în browser",
            ));
            1
        }
    };
    Ok(ExitCode::from(code))
}

async fn real_main() -> Result<ExitCode> {
    i18n::set(Language::Auto);
    let (command, path) = parse_args()?;
    if let Command::Help = command {
        println!("{}", help());
        return Ok(ExitCode::SUCCESS);
    }
    let cfg = Config::load(&path)?;
    i18n::set(cfg.language);
    if let Command::Status = command {
        return status(&cfg).await;
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    init_log(
        &dir.join(
            cfg.log_file
                .as_deref()
                .unwrap_or(Path::new("captive-auto.log")),
        ),
    )?;
    match run(&cfg, &dir.join("captive-auto.state")).await {
        Ok(code) => Ok(code),
        Err(e) => {
            error!("{e:#}");
            Ok(ExitCode::FAILURE)
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    real_main().await.unwrap_or_else(|e| {
        eprintln!("{e:#}");
        ExitCode::FAILURE
    })
}
