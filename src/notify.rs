use crate::trf;
use std::path::Path;
use std::time::Duration;
use tracing::warn;

const REPEAT_AFTER: Duration = Duration::from_secs(12 * 3600);

/// Уведомление о той же проблеме в той же сети повторяется не чаще раза в 12 часов:
/// автозапуск проверяет сеть каждые несколько минут.
pub fn should_notify(state: &Path, key: &str) -> bool {
    let recent = std::fs::metadata(state)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|e| e < REPEAT_AFTER));
    if recent && std::fs::read_to_string(state).is_ok_and(|s| s == key) {
        return false;
    }
    if let Err(e) = std::fs::write(state, key) {
        warn!(
            "{}",
            trf!(
                "cannot write {}: {e}",
                "не удалось записать {}: {e}",
                "nu se poate scrie {}: {e}",
                state.display()
            )
        );
    }
    true
}

pub fn show(title: &str, body: &str) {
    let shown = notify_rust::Notification::new()
        .appname("captive-auto")
        .summary(title)
        .body(body)
        .show();
    if let Err(e) = shown {
        warn!(
            "{}",
            trf!(
                "notification not shown: {e}",
                "уведомление не показано: {e}",
                "notificarea nu a fost afișată: {e}"
            )
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_only_for_new_problem() {
        let f = std::env::temp_dir().join(format!("captive-auto-state-{}", std::process::id()));
        let _ = std::fs::remove_file(&f);
        assert!(should_notify(&f, "a|captcha"));
        assert!(!should_notify(&f, "a|captcha"));
        assert!(should_notify(&f, "b|captcha"));
        std::fs::remove_file(&f).unwrap();
    }
}
