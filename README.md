![captive-auto](assets/banner.svg)

**English** · [Русский](README.ru.md) · [Română](README.ro.md)

[![CI](https://github.com/AgressiveRuiner/captive-auto/actions/workflows/ci.yml/badge.svg)](https://github.com/AgressiveRuiner/captive-auto/actions/workflows/ci.yml)

Free Wi-Fi in hotels and cafes often opens only after a page with an "I accept the terms" checkbox and a "Connect" button. `captive-auto` gets through that page for you, but only on networks you have allowed.

- **Your list only.** On a network outside `whitelist` the program does not send a single request.
- **Portals in 14 languages.** English, Russian, German, French, Spanish, Portuguese, Italian, Romanian, Ukrainian, Polish, Turkish, Chinese, Japanese and Korean. You can add your own phrases in the config.
- **No browser at first.** Chrome, Edge or Chromium starts only when the portal cannot be passed without it, for example when it relies on JavaScript.
- **No unwanted clicks.** Payment, refusal, sign-up and social login buttons are skipped, and newsletter checkboxes stay unticked.
- **No bypassing captchas or passwords.** The program logs the problem and shows a notification; the rest is up to you.

## How it works

```mermaid
flowchart TD
    A[Start] --> B{Network in whitelist?}
    B -- no --> Z[Exit, nothing sent]
    B -- yes --> C{Already online?}
    C -- yes --> Y[Done]
    C -- no, portal found --> D[Fast mode: parse the HTML and submit the form]
    D -- passed --> Y
    D -- not enough --> E[Hidden browser with a temporary profile]
    E -- passed --> Y
    D -- captcha or login fields --> F[Log and notification]
    E -- captcha or login fields --> F
```

## Installation

You need [Rust](https://rustup.rs) (on Windows, together with Visual Studio Build Tools).

```sh
git clone https://github.com/AgressiveRuiner/captive-auto.git
cd captive-auto
cargo build --release
```

Put `target/release/captive-auto` (`captive-auto.exe` on Windows) and `config.toml` in the same folder and add your networks:

```toml
whitelist = ["Hotel Guest", "Cafe"]
```

The name must match exactly, including case. `captive-auto status` shows the current one.

## Usage

| Command | What it does |
| --- | --- |
| `captive-auto` | checks the network and gets through the portal |
| `captive-auto status` | shows the current network and whether it is allowed, without sending anything |
| `captive-auto --config <file>` | uses a config from another location |

| Exit code | Meaning |
| --- | --- |
| `0` | online, or the network is not on the list |
| `1` | error |
| `2` | needs a human: captcha or login fields |

Messages and the log are in English, Russian or Romanian: the language of the system, or the one set in `language`.

The program checks once and exits, so a scheduler has to run it regularly. Example for Windows, every 10 minutes and without a window:

```powershell
schtasks /Create /TN captive-auto /SC MINUTE /MO 10 /TR "conhost.exe --headless C:\captive-auto\captive-auto.exe"
```

## Settings

Settings live in [`config.toml`](config.toml); only `whitelist` is required. The main ones:

| Setting | Default | Purpose |
| --- | --- | --- |
| `whitelist` | `[]` | allowed networks |
| `notifications` | `true` | notifications, at most once every 12 hours for the same problem |
| `log_file` | `captive-auto.log` | log file, next to the config by default |
| `language` | `auto` | messages and log: `auto`, `en`, `ru` or `ro` |
| `http.max_steps` | `5` | how many portal pages to go through in a row |
| `browser.enabled` | `true` | allow starting a browser |
| `browser.headless` | `true` | `false` shows the browser window, useful for debugging |
| `patterns.accept` | `[]` | your own labels for accept buttons |
| `patterns.terms` | `[]` | your own text for the terms checkbox |
| `patterns.deny` | `[]` | buttons that must never be clicked |

## Privacy

- The program itself contacts only the `probe_url` check address and the portal.
- URLs are logged without their parameters, because portals put MAC addresses and tokens there.
- The browser runs with an empty temporary profile and has no access to your cookies or passwords.

By adding a network to the list, you agree to its portal's terms in advance.

## Project status

Tested on Windows 11 against test portals, including a JavaScript portal in real Chrome. It has also passed a real hotel portal that needed the browser mode. It has not yet been tried on a physical Mac. Linux is not supported.

```sh
cargo test    # requires Chrome or Edge
```

## License

[MIT](LICENSE)
