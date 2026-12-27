use anyhow::{Context, Result, bail};
use captive_auto::{config::Config, engine, engine::Outcome, notify, ssid};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, fmt::time::ChronoLocal, prelude::*};

const HELP: &str = "\
captive-auto: автоподтверждение бесплатных Wi-Fi из whitelist

  captive-auto [run]     проверить сеть и пройти портал
  captive-auto status    показать сеть и разрешена ли она, ничего не отправляя

  --config <файл>        по умолчанию config.toml рядом с программой

Код выхода: 0 интернет есть или сеть не в whitelist, 1 ошибка, 2 нужен человек";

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
            Some("--config") => config = Some(args.next().context("после --config нужен путь")?),
            _ => bail!("неизвестный аргумент {a:?}\n\n{HELP}"),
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
        .with_context(|| format!("не удалось открыть лог {}", path.display()))?;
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

async fn status(cfg: &Config) -> Result<ExitCode> {
    let ssids = ssid::current().await?;
    if ssids.is_empty() {
        println!("Wi-Fi не подключён");
    }
    for s in &ssids {
        let verdict = if cfg.whitelist.contains(s) {
            "в whitelist"
        } else {
            "не в whitelist"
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
            "пропуск: {}",
            if name.is_empty() {
                "Wi-Fi не подключён"
            } else {
                &name
            }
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
            info!("{name}: интернет уже есть");
            let _ = std::fs::remove_file(state);
            0
        }
        Outcome::Connected => {
            info!("{name}: портал пройден, интернет есть");
            let _ = std::fs::remove_file(state);
            0
        }
        Outcome::Blocked(b) => {
            warn!("{name}: {b}, автоматически не прохожу");
            alert(&format!("Войдите вручную: {b}"));
            2
        }
        Outcome::Failed(why) => {
            error!("{name}: портал не пройден: {why}");
            alert("Портал не удалось пройти автоматически, откройте его в браузере");
            1
        }
    };
    Ok(ExitCode::from(code))
}

async fn real_main() -> Result<ExitCode> {
    let (command, path) = parse_args()?;
    if let Command::Help = command {
        println!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let cfg = Config::load(&path)?;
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
