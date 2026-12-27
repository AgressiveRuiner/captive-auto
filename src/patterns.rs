//! Мультиязычный словарь и сопоставление подписей.

use crate::config::Patterns;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[rustfmt::skip]
const ACCEPT: &[&str] = &[
    // ru
    "подключиться", "подключить", "подключение", "войти", "вход", "принять", "принимаю",
    "продолжить", "согласен", "согласна", "соглашаюсь", "далее", "начать", "выйти в интернет",
    // en
    "connect", "accept", "agree", "continue", "go online", "get online", "log in", "login",
    "sign in", "submit", "proceed", "ok", "okay", "start", "i accept", "i agree", "get connected",
    "get started", "free wifi", "free wi fi", "free access",
    // de
    "verbinden", "akzeptieren", "akzeptiere", "zustimmen", "stimme zu", "weiter", "anmelden",
    "einloggen", "los geht's", "los gehts", "einverstanden",
    // fr
    "connecter", "connexion", "accepter", "continuer", "j'accepte", "accepte", "valider",
    "accéder", "se connecter", "commencer",
    // es / pt
    "conectar", "conectarse", "conéctate", "aceptar", "acepto", "continuar", "entrar", "acceder",
    "iniciar", "aceitar", "aceito", "concordo", "conectar se", "avançar",
    // it
    "connetti", "connettiti", "accetta", "continua", "accedi", "accetto", "prosegui", "avanti",
    // ro
    "conectare", "conectează", "conectează te", "acceptă", "continuă", "de acord", "autentificare",
    // uk
    "підключитися", "підключитись", "прийняти", "приймаю", "продовжити", "увійти",
    "погоджуюсь", "погоджуюся", "далі", "почати",
    // pl
    "połącz", "połącz się", "akceptuj", "akceptuję", "kontynuuj", "zaloguj", "zaloguj się",
    "zgadzam się", "dalej",
    // tr
    "bağlan", "kabul et", "kabul ediyorum", "devam et", "devam", "giriş", "giriş yap", "onayla",
    "onaylıyorum",
    // zh / ja / ko
    "连接", "連接", "連線", "同意", "接受", "继续", "繼續", "登录", "登入", "接続", "同意する",
    "続行", "続ける", "ログイン", "연결", "동의", "계속", "로그인", "접속",
];

#[rustfmt::skip]
const TERMS: &[&str] = &[
    "условия", "условиями", "условий", "правила", "правилами", "соглашение", "соглашением",
    "соглашения", "оферта", "офертой", "политикой", "обработку персональных данных",
    "terms", "conditions", "terms of use", "terms of service", "policy", "tos", "t c",
    "rules", "user agreement",
    "nutzungsbedingungen", "agb", "bedingungen", "datenschutz", "datenschutzerklärung",
    "conditions générales", "cgu", "règlement", "politique",
    "términos", "condiciones", "política", "termos", "condições",
    "termini", "condizioni", "informativa",
    "termeni", "termenii", "condiții", "condițiile",
    "умови", "умовами", "умов", "правил", "угоди", "угодою",
    "regulamin", "regulaminu", "warunki", "zasady",
    "koşullar", "koşulları", "şartlar", "şartları", "sözleşme", "sözleşmesi",
    "条款", "條款", "协议", "協議", "規約", "利用規約", "약관", "이용약관",
];

/// Отказ, оплата, соцсети: такие кнопки не нажимаются никогда.
#[rustfmt::skip]
const DENY: &[&str] = &[
    "не согласен", "не согласна", "не принимаю", "не принимать", "отказаться", "отклонить",
    "отмена", "купить", "оплатить", "оплата", "выйти", "отключиться", "регистрация",
    "decline", "disagree", "reject", "refuse", "cancel", "do not", "don't", "not agree",
    "not accept", "logout", "log out", "sign out", "disconnect", "buy", "pay", "purchase",
    "premium", "upgrade", "subscribe", "register", "sign up",
    "facebook", "google", "twitter", "instagram", "linkedin", "vk", "вконтакте", "apple",
    "ablehnen", "abbrechen", "nicht", "kaufen", "bezahlen", "kostenpflichtig", "abmelden",
    "refuser", "annuler", "acheter", "payer", "déconnexion", "ne pas", "n'accepte pas",
    "rechazar", "cancelar", "comprar", "pagar", "no acepto", "recusar", "não aceito",
    "não concordo", "desconectar",
    "rifiuta", "annulla", "acquista", "paga", "non accetto", "disconnetti",
    "refuz", "refuză", "anulează", "anulare", "cumpără", "plătește", "nu accept",
    "nu sunt de acord", "deconectare",
    "не погоджуюсь", "не погоджуюся", "не приймаю", "відхилити", "скасувати", "купити",
    "сплатити", "вийти",
    "odrzuć", "anuluj", "kup", "zapłać", "nie zgadzam się", "nie akceptuję", "wyloguj",
    "reddet", "iptal", "satın al", "öde", "kabul etmiyorum", "çıkış",
    "不同意", "拒绝", "拒絕", "取消", "购买", "購買", "支付", "断开", "同意しない", "同意しません",
    "拒否", "キャンセル", "購入", "ログアウト", "切断", "동의하지", "거부", "취소", "구매", "결제",
    "로그아웃",
];

/// Необязательные подписки: галочки рядом с таким текстом не ставятся.
#[rustfmt::skip]
const MARKETING: &[&str] = &[
    "рассылка", "рассылку", "рассылки", "рекламу", "рекламные", "рекламных", "новости", "акциях",
    "newsletter", "marketing", "promotional", "promotions", "offers", "news", "advertising",
    "werbung", "angebote", "publicité", "offres", "publicidad", "ofertas", "publicidade",
    "novidades", "pubblicità", "offerte", "oferte", "publicitate", "розсилку", "рекламу",
    "marketingowe", "oferty", "kampanya", "reklam", "营销", "广告", "メルマガ", "広告", "마케팅",
    "광고",
];

/// Атрибуты id/name/class у кнопок и чекбоксов, не зависят от языка страницы.
static HINT_YES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)accept|agree|connect|continue|log_?-?in|sign_?-?in|submit|proceed|go_?-?online",
    )
    .unwrap()
});
static HINT_NO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)disagree|disconnect|decline|cancel|reject|logout|social|facebook|google|pay|buy|register|lang")
        .unwrap()
});
static HINT_TERMS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)terms|agree|accept|consent|policy|rules|(^|[^a-z])(tos|agb|cgu|tnc|eula)([^a-z]|$)",
    )
    .unwrap()
});
static HINT_MARKETING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)newsletter|marketing|promo|subscri|advert|offers").unwrap());
static PRICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)[$€£₽₴₺¥₩]\s*\d|\d\s*([$€£₽₴₺¥₩]|(usd|eur|руб|грн|pln|lei|ron|zł)([^\p{L}]|$))",
    )
    .unwrap()
});
static CREDENTIAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)user|login|passw|passcode|e-?mail|phone|mobile|msisdn|voucher|room|surname|last_?-?name|otp|(^|[^a-z])(sms|pin|code|tel)([^a-z]|$)|логин|парол|телефон|почт|номер|код",
    )
    .unwrap()
});

/// Нижний регистр, без диакритики, только слова через один пробел.
pub fn normalize(s: &str) -> String {
    let folded: String = s
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '’' | '‘' | '`' | '´' | 'ʼ' => '\'',
            c if c.is_alphanumeric() || c == '\'' => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Письменности без пробелов между словами (и корейский с приклеенными окончаниями).
fn is_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32, 0x1100..=0x11FF | 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF)
    })
}

struct Set(Vec<(String, bool)>);

impl Set {
    fn new(builtin: &[&str], extra: &[String]) -> Self {
        Self(
            builtin
                .iter()
                .copied()
                .chain(extra.iter().map(String::as_str))
                .map(|p| (normalize(p), is_cjk(p)))
                .filter(|(p, _)| !p.is_empty())
                .collect(),
        )
    }

    fn hit(&self, normalized: &str) -> bool {
        let padded = format!(" {normalized} ");
        self.0.iter().any(|(p, cjk)| {
            if *cjk {
                normalized.contains(p.as_str())
            } else {
                padded.contains(&format!(" {p} "))
            }
        })
    }

    fn exact(&self, normalized: &str) -> bool {
        self.0.iter().any(|(p, _)| p == normalized)
    }
}

pub struct Matcher {
    accept: Set,
    terms: Set,
    deny: Set,
    marketing: Set,
}

impl Matcher {
    pub fn new(extra: &Patterns) -> Self {
        Self {
            accept: Set::new(ACCEPT, &extra.accept),
            terms: Set::new(TERMS, &extra.terms),
            deny: Set::new(DENY, &extra.deny),
            marketing: Set::new(MARKETING, &[]),
        }
    }

    /// `label` видит человек, `hint` состоит из id/name/class.
    pub fn is_denied(&self, label: &str, hint: &str) -> bool {
        self.deny.hit(&normalize(label)) || PRICE.is_match(label) || HINT_NO.is_match(hint)
    }

    /// Насколько элемент похож на кнопку согласия. `None`: не похож или запрещён.
    pub fn accept_score(&self, label: &str, hint: &str) -> Option<u32> {
        if self.is_denied(label, hint) {
            return None;
        }
        let n = normalize(label);
        if self.accept.exact(&n) {
            Some(100)
        } else if n.chars().count() <= 80 && self.accept.hit(&n) {
            Some(60)
        } else if HINT_YES.is_match(hint) && !self.terms.hit(&n) {
            Some(30)
        } else {
            None
        }
    }

    pub fn is_marketing(&self, context: &str, hint: &str) -> bool {
        self.marketing.hit(&normalize(context)) || HINT_MARKETING.is_match(hint)
    }

    /// Нужно ли поставить галочку.
    pub fn is_consent(&self, context: &str, hint: &str, required: bool) -> bool {
        if required {
            return true;
        }
        let n = normalize(context);
        if self.deny.hit(&n) || self.is_marketing(context, hint) {
            return false;
        }
        self.terms.hit(&n) || self.accept.hit(&n) || HINT_TERMS.is_match(hint)
    }
}

/// Поле, в которое человек вводит логин, телефон, номер комнаты, ваучер и т. п.
pub fn is_credential_hint(hint: &str) -> bool {
    CREDENTIAL.is_match(hint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> Matcher {
        Matcher::new(&Patterns::default())
    }

    #[test]
    fn every_requested_label_is_accepted() {
        #[rustfmt::skip]
        let labels = [
            "Подключиться", "Войти", "Принять", "Продолжить", "Согласен", "Далее", "Начать",
            "Connect", "Accept", "Agree", "Continue", "Go online", "Get online", "Log in", "Login",
            "Submit", "Proceed", "OK", "Start", "I accept",
            "Verbinden", "Akzeptieren", "Zustimmen", "Weiter", "Anmelden", "Los geht's", "Los geht’s",
            "Connecter", "Accepter", "Continuer", "J'accepte", "Valider", "Accéder",
            "Conectar", "Aceptar", "Continuar", "Entrar", "Acceder", "Aceitar", "Concordo",
            "Connetti", "Accetta", "Continua", "Accedi", "Accetto",
            "Conectare", "Acceptă", "Accept", "Continuă", "De acord",
            "Підключитися", "Прийняти", "Продовжити", "Увійти", "Погоджуюсь", "Далі",
            "Połącz", "Akceptuj", "Kontynuuj", "Zaloguj", "Zgadzam się",
            "Bağlan", "Kabul et", "Devam et", "Giriş", "GİRİŞ", "Onayla",
            "连接", "同意", "继续", "登录", "接続", "同意する", "続行", "연결", "동의", "계속",
        ];
        let m = m();
        for l in labels {
            assert_eq!(m.accept_score(l, ""), Some(100), "{l}");
            assert!(
                m.accept_score(&format!("» {} «", l.to_uppercase()), "")
                    .is_some(),
                "{l}"
            );
        }
    }

    #[test]
    fn terms_words_mark_checkboxes_but_not_buttons() {
        let m = m();
        for t in [
            "Terms",
            "Nutzungsbedingungen",
            "Conditions",
            "Termos",
            "Termini",
            "Termeni",
        ] {
            assert!(m.is_consent(t, "", false), "{t}");
            assert_eq!(m.accept_score(t, ""), None, "{t}");
        }
    }

    #[test]
    fn refusals_payments_and_social_logins_are_never_clicked() {
        #[rustfmt::skip]
        let labels = [
            "Disagree", "I do not accept", "Не согласен", "Не погоджуюсь", "不同意", "同意しない",
            "동의하지 않음", "Nicht akzeptieren", "Nu sunt de acord", "Connect with Facebook",
            "Continue for $5", "Подключиться за 100 руб", "Buy and connect", "Premium: continue",
            "Disconnect", "Je n'accepte pas", "Nie zgadzam się",
        ];
        let m = m();
        for l in labels {
            assert_eq!(m.accept_score(l, "btn-accept"), None, "{l}");
        }
    }

    #[test]
    fn words_match_whole_not_as_fragments() {
        let m = m();
        assert_eq!(m.accept_score("Bookstore", ""), None); // ok, store
        assert_eq!(m.accept_score("Reconnecting tips", ""), None);
        assert_eq!(m.accept_score("Начальная страница", ""), None);
    }

    #[test]
    fn marketing_checkbox_is_skipped_unless_required() {
        let m = m();
        assert!(!m.is_consent("I agree to receive marketing emails", "", false));
        assert!(!m.is_consent("Согласен получать рассылку", "", false));
        assert!(!m.is_consent("", "newsletter_accept", false));
        assert!(m.is_consent("anything", "", true));
    }

    #[test]
    fn config_extends_dictionary() {
        let p = Patterns {
            accept: vec!["Csatlakozás".into()],
            terms: vec!["feltételek".into()],
            deny: vec!["mégse".into()],
        };
        let m = Matcher::new(&p);
        assert_eq!(m.accept_score("CSATLAKOZÁS", ""), Some(100));
        assert!(m.is_consent("Elfogadom: feltételek", "", false));
        assert_eq!(m.accept_score("Mégse", "accept"), None);
    }

    #[test]
    fn credential_hints() {
        for h in [
            "username",
            "email",
            "room_number",
            "voucher-code",
            "tel",
            "Номер телефона",
        ] {
            assert!(is_credential_hint(h), "{h}");
        }
        for h in ["hotel", "comment", "encoding"] {
            assert!(!is_credential_hint(h), "{h}");
        }
    }
}
