//! Picks the UI language. Translations are bundled from `translations/*/LC_MESSAGES/gaming-hub.po`.

use crate::settings::Language;

pub const SUPPORTED: [&str; 3] = ["en", "ru", "cs"];

/// The language the UI should use for a setting, resolving "System".
pub fn resolve(language: Language) -> &'static str {
    if let Some(code) = language.code() {
        return code;
    }
    let system = crate::platform::system_language().unwrap_or_default();
    SUPPORTED.iter().copied().find(|c| *c == system).unwrap_or("en")
}

pub fn apply(language: Language) {
    let code = resolve(language);
    if let Err(e) = slint::select_bundled_translation(code) {
        log::warn!("could not switch language to {code}: {e}");
    }
}
