![captive-auto](assets/banner.svg)

[English](README.md) · [Русский](README.ru.md) · **Română**

[![CI](https://github.com/AgressiveRuiner/captive-auto/actions/workflows/ci.yml/badge.svg)](https://github.com/AgressiveRuiner/captive-auto/actions/workflows/ci.yml)

Wi-Fi-ul gratuit din hoteluri și cafenele se deschide adesea doar după o pagină cu caseta „Accept condițiile” și butonul „Conectare”. `captive-auto` trece de această pagină în locul dvs., dar numai în rețelele pe care le-ați permis.

- **Doar lista dvs.** Într-o rețea din afara `whitelist` programul nu trimite nicio cerere.
- **Portaluri în 14 limbi.** Engleză, rusă, germană, franceză, spaniolă, portugheză, italiană, română, ucraineană, poloneză, turcă, chineză, japoneză și coreeană. Puteți adăuga propriile expresii în configurație.
- **La început fără browser.** Chrome, Edge sau Chromium pornește doar când portalul nu poate fi trecut altfel, de exemplu când se bazează pe JavaScript.
- **Fără apăsări nedorite.** Butoanele de plată, refuz, înregistrare și conectare prin rețele sociale sunt ignorate, iar casetele de newsletter rămân nebifate.
- **Fără ocolirea captcha sau a parolelor.** Programul notează problema în jurnal și afișează o notificare; restul depinde de dvs.

## Cum funcționează

```mermaid
flowchart TD
    A[Pornire] --> B{Rețeaua este în whitelist?}
    B -- nu --> Z[Ieșire, nu s-a trimis nimic]
    B -- da --> C{Există deja internet?}
    C -- da --> Y[Gata]
    C -- nu, portal găsit --> D[Modul rapid: analizează HTML-ul și trimite formularul]
    D -- trecut --> Y
    D -- nu este suficient --> E[Browser ascuns cu profil temporar]
    E -- trecut --> Y
    D -- captcha sau câmpuri de conectare --> F[Jurnal și notificare]
    E -- captcha sau câmpuri de conectare --> F
```

## Instalare

Aveți nevoie de [Rust](https://rustup.rs) (în Windows, împreună cu Visual Studio Build Tools).

```sh
git clone https://github.com/AgressiveRuiner/captive-auto.git
cd captive-auto
cargo build --release
```

Puneți `target/release/captive-auto` (în Windows `captive-auto.exe`) și `config.toml` în același folder și adăugați rețelele dvs. Configurația cu explicații în română este în [`config.ro.toml`](config.ro.toml); la copiere numiți fișierul `config.toml`.

```toml
whitelist = ["Hotel Guest", "Cafe"]
```

Numele trebuie să coincidă exact, inclusiv majusculele. Numele curent îl arată `captive-auto status`.

## Utilizare

| Comandă | Ce face |
| --- | --- |
| `captive-auto` | verifică rețeaua și trece de portal |
| `captive-auto status` | arată rețeaua curentă și dacă este permisă, fără să trimită nimic |
| `captive-auto --config <fișier>` | folosește o configurație din alt loc |

| Cod de ieșire | Semnificație |
| --- | --- |
| `0` | există internet sau rețeaua nu este în listă |
| `1` | eroare |
| `2` | este nevoie de om: captcha sau câmpuri de conectare |

Mesajele și jurnalul sunt în engleză, rusă sau română: în limba sistemului sau în cea setată la `language`.

Programul verifică o singură dată și se închide, așa că trebuie pornit regulat de un planificator. Exemplu pentru Windows, la fiecare 10 minute și fără fereastră:

```powershell
schtasks /Create /TN captive-auto /SC MINUTE /MO 10 /TR "conhost.exe --headless C:\captive-auto\captive-auto.exe"
```

## Setări

Setările sunt în `config.toml`; doar `whitelist` este obligatoriu. Cele principale:

| Setare | Implicit | Rol |
| --- | --- | --- |
| `whitelist` | `[]` | rețelele permise |
| `notifications` | `true` | notificări, cel mult o dată la 12 ore pentru aceeași problemă |
| `log_file` | `captive-auto.log` | fișierul jurnal, implicit lângă configurație |
| `language` | `auto` | mesaje și jurnal: `auto`, `en`, `ru` sau `ro` |
| `http.max_steps` | `5` | câte pagini de portal se parcurg la rând |
| `browser.enabled` | `true` | permite pornirea unui browser |
| `browser.headless` | `true` | `false` arată fereastra browserului, util la depanare |
| `patterns.accept` | `[]` | textele dvs. pentru butoanele de acceptare |
| `patterns.terms` | `[]` | textul dvs. de lângă caseta cu condițiile |
| `patterns.deny` | `[]` | butoane care nu trebuie apăsate niciodată |

## Confidențialitate

- Programul însuși contactează doar adresa de verificare `probe_url` și portalul.
- Adresele se scriu în jurnal fără parametri, deoarece portalurile pun acolo adrese MAC și tokenuri.
- Browserul rulează cu un profil temporar gol și nu are acces la cookie-urile sau parolele dvs.

Adăugând o rețea în listă, acceptați din timp condițiile portalului ei.

## Starea proiectului

Testat în Windows 11 pe portaluri de probă, inclusiv pe unul cu JavaScript în Chrome real. A trecut și de portalul real al unui hotel, pentru care a fost nevoie de browser. Nu a fost încă încercat pe un Mac fizic. Linux nu este acceptat.

```sh
cargo test    # necesită Chrome sau Edge
```

## Licență

[MIT](LICENSE)
