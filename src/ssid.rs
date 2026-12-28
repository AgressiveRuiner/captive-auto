//! Имена Wi-Fi сетей, к которым подключён компьютер.

use anyhow::Result;

/// Вывод `netsh wlan show interfaces`. Ключ `SSID` не переводится ни в одной локали,
/// `BSSID` / `AP BSSID` отсекаются точным сравнением.
pub fn parse_netsh(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|l| l.split_once(':'))
        .filter(|(k, _)| k.trim() == "SSID")
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}

/// `networksetup -listallhardwareports` -> имя устройства Wi-Fi (`en0`).
pub fn parse_wifi_device(out: &str) -> Option<String> {
    let mut lines = out.lines();
    lines.find(|l| matches!(l.trim(), "Hardware Port: Wi-Fi" | "Hardware Port: AirPort"))?;
    lines
        .next()?
        .trim()
        .strip_prefix("Device: ")
        .map(str::to_string)
}

/// `networksetup -getairportnetwork en0`.
pub fn parse_airport_network(out: &str) -> Option<String> {
    let name = out.trim().strip_prefix("Current Wi-Fi Network: ")?;
    (!name.is_empty()).then(|| name.to_string())
}

/// `ipconfig getsummary en0`. Новые macOS могут скрывать имя как `<redacted>`.
pub fn parse_ipconfig_summary(out: &str) -> Option<String> {
    out.lines()
        .filter_map(|l| l.split_once(" : "))
        .find(|(k, _)| k.trim() == "SSID")
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty() && v != "<redacted>")
}

#[cfg(windows)]
pub async fn current() -> Result<Vec<String>> {
    // Отдельная скрытая консоль: chcp даёт UTF-8 для нелатинских SSID
    // и не меняет кодировку в окне пользователя.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = tokio::process::Command::new("cmd")
        .raw_arg("/d /c chcp 65001>nul & netsh wlan show interfaces")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await?;
    let text = String::from_utf8_lossy(&out.stdout);
    let ssids = parse_netsh(&text);
    if ssids.is_empty() && !out.status.success() {
        // Например, Windows 11 требует разрешить доступ к местоположению.
        anyhow::bail!(
            "{}",
            crate::trf!(
                "netsh returned no network: {}",
                "netsh не вернул сеть: {}",
                "netsh nu a returnat nicio rețea: {}",
                text.trim()
            )
        );
    }
    Ok(ssids)
}

#[cfg(target_os = "macos")]
pub async fn current() -> Result<Vec<String>> {
    async fn run(cmd: &str, args: &[&str]) -> Result<String> {
        let out = tokio::process::Command::new(cmd)
            .args(args)
            .output()
            .await?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
    let ports = run("/usr/sbin/networksetup", &["-listallhardwareports"]).await?;
    let dev = parse_wifi_device(&ports).unwrap_or_else(|| "en0".into());
    let direct = run("/usr/sbin/networksetup", &["-getairportnetwork", &dev]).await?;
    if let Some(s) = parse_airport_network(&direct) {
        return Ok(vec![s]);
    }
    let summary = run("/usr/sbin/ipconfig", &["getsummary", &dev]).await?;
    if summary.contains("<redacted>") {
        anyhow::bail!(
            "{}",
            crate::i18n::tr(
                "macOS hides the network name; run once: sudo ipconfig setverbose 1",
                "macOS скрывает имя сети; один раз выполните: sudo ipconfig setverbose 1",
                "macOS ascunde numele rețelei; rulați o dată: sudo ipconfig setverbose 1"
            )
        );
    }
    Ok(parse_ipconfig_summary(&summary).into_iter().collect())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub async fn current() -> Result<Vec<String>> {
    anyhow::bail!(
        "{}",
        crate::i18n::tr(
            "only Windows and macOS are supported",
            "поддерживаются только Windows и macOS",
            "sunt acceptate doar Windows și macOS"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netsh_english_and_russian() {
        let en = "    State                  : connected\r\n    SSID                   : Hotel Guest\r\n    AP BSSID               : 00:11:22:33:44:55\r\n    Profile                : Hotel Guest \r\n";
        assert_eq!(parse_netsh(en), ["Hotel Guest"]);
        let ru = "    Состояние              : подключено\r\n    SSID                   : Кафе: Уют\r\n    BSSID                  : 00:11:22:33:44:55\r\n";
        assert_eq!(parse_netsh(ru), ["Кафе: Уют"]);
        assert!(parse_netsh("    State : disconnected\r\n").is_empty());
    }

    #[test]
    fn macos_outputs() {
        let ports = "Hardware Port: Ethernet\nDevice: en5\n\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: x\n";
        assert_eq!(parse_wifi_device(ports).as_deref(), Some("en0"));
        assert_eq!(
            parse_airport_network("Current Wi-Fi Network: Cafe\n").as_deref(),
            Some("Cafe")
        );
        assert_eq!(
            parse_airport_network("You are not associated with an AirPort network.\n"),
            None
        );
        assert_eq!(
            parse_ipconfig_summary("  BSSID : a:b\n  SSID : Cafe\n").as_deref(),
            Some("Cafe")
        );
        assert_eq!(parse_ipconfig_summary("  SSID : <redacted>\n"), None);
    }
}
