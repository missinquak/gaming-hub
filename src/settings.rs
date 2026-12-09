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
    /// How the Matugen theme picks its colours.
    pub matugen: Matugen,
    // The custom font needs no setting: it is in use while its file exists (src/fonts.rs).
}

/// Where the Matugen theme takes its seed colour from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MatugenSource {
    /// The home screen wallpaper's main colour, as Android reports it.
    #[default]
    Wallpaper,
    /// The profile picture's colour (photo or built-in icon colour).
    Avatar,
    /// A colour the user picked.
    Color,
}

impl MatugenSource {
    pub const ALL: [MatugenSource; 3] = [MatugenSource::Wallpaper, MatugenSource::Avatar, MatugenSource::Color];

    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0) as i32
    }

    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }
}

/// Matugen's scheme types (`matugen -t scheme-...`), in the order the UI lists them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MatugenVariant {
    #[default]
    TonalSpot,
    Content,
    Expressive,
    Fidelity,
    FruitSalad,
    Monochrome,
    Neutral,
    Rainbow,
    Vibrant,
}

impl MatugenVariant {
    pub const ALL: [MatugenVariant; 9] = [
        MatugenVariant::TonalSpot,
        MatugenVariant::Content,
        MatugenVariant::Expressive,
        MatugenVariant::Fidelity,
        MatugenVariant::FruitSalad,
        MatugenVariant::Monochrome,
        MatugenVariant::Neutral,
        MatugenVariant::Rainbow,
        MatugenVariant::Vibrant,
    ];

    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|v| *v == self).unwrap_or(0) as i32
    }

    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Matugen {
    pub source: MatugenSource,
    /// The picked colour as 0xRRGGBB, used with `MatugenSource::Color`.
    pub color: u32,
    pub variant: MatugenVariant,
}

impl Default for Matugen {
    fn default() -> Self {
        Self { source: MatugenSource::Wallpaper, color: crate::themes::FALLBACK_SEED, variant: MatugenVariant::TonalSpot }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            animations: true,
            animation_style: AnimationStyle::Expressive,
            playtime_tracking: false,
            theme_mode: ThemeMode::System,
            dark_theme: crate::themes::MATUGEN.into(),
            light_theme: crate::themes::MATUGEN.into(),
            navbar_scale: 100,
            matugen: Matugen::default(),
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
