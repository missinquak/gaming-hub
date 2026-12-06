//! App settings, stored in `settings.json`.

use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    English,
    Russian,
    Czech,
}

impl Language {
    /// Order matches the language list in the UI.
    pub const ALL: [Language; 4] = [Language::System, Language::English, Language::Russian, Language::Czech];

    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|l| *l == self).unwrap_or(0) as i32
    }

    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }

    /// Translation folder name, `None` for "follow the system".
    pub fn code(self) -> Option<&'static str> {
        match self {
            Language::System => None,
            Language::English => Some("en"),
            Language::Russian => Some("ru"),
            Language::Czech => Some("cs"),
        }
    }
}

/// MD3 motion scheme used for animations.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnimationStyle {
    #[default]
    Expressive,
    Normal,
    Calm,
}

impl AnimationStyle {
    pub fn index(self) -> i32 {
        match self {
            AnimationStyle::Expressive => 0,
            AnimationStyle::Normal => 1,
            AnimationStyle::Calm => 2,
        }
    }

    pub fn from_index(i: i32) -> Self {
        match i {
            1 => AnimationStyle::Normal,
            2 => AnimationStyle::Calm,
            _ => AnimationStyle::Expressive,
        }
    }
}

/// Whether the app uses its light or its dark theme.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the system's dark theme setting.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    /// Same numbers as `Theme.mode` in theme.slint.
    pub fn index(self) -> i32 {
        match self {
            ThemeMode::System => 0,
            ThemeMode::Light => 1,
            ThemeMode::Dark => 2,
        }
    }

    pub fn from_index(i: i32) -> Self {
        match i {
            1 => ThemeMode::Light,
            2 => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub animations: bool,
    pub animation_style: AnimationStyle,
    /// Only the preference for now; tracking itself comes with game detection.
    pub playtime_tracking: bool,
    pub theme_mode: ThemeMode,
    /// Theme ids (see src/themes) used in dark and in light mode.
    pub dark_theme: String,
    pub light_theme: String,
    /// Navigation bar size in percent (80-150).
    pub navbar_scale: u32,
    // Reserved for later phases: font.
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            animations: true,
            animation_style: AnimationStyle::Expressive,
            playtime_tracking: false,
            theme_mode: ThemeMode::System,
            dark_theme: crate::themes::DEFAULT_DARK.into(),
            light_theme: crate::themes::DEFAULT_LIGHT.into(),
            navbar_scale: 100,
        }
    }
}

impl Settings {
    pub const NAVBAR_SCALE: std::ops::RangeInclusive<u32> = 80..=150;

    pub fn load() -> Self {
        let mut s: Self = crate::storage::load_json(FILE);
        s.navbar_scale = clamp_scale(s.navbar_scale);
        s
    }

    pub fn save(&self) {
        let mut s = self.clone();
        s.navbar_scale = clamp_scale(s.navbar_scale);
        if let Err(e) = crate::storage::save_json(FILE, &s) {
            log::error!("could not save settings: {e}");
        }
    }
}

fn clamp_scale(percent: u32) -> u32 {
    percent.clamp(*Settings::NAVBAR_SCALE.start(), *Settings::NAVBAR_SCALE.end())
}
