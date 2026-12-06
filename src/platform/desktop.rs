//! Desktop implementation, used to run the UI on a PC during development.

use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("gaming-hub")
}

/// Two-letter code of the system language, e.g. "en".
pub fn system_language() -> Option<String> {
    sys_locale::get_locale().map(|l| l.chars().take(2).collect::<String>().to_lowercase())
}

/// Development stand-in for the system photo picker: takes the newest image
/// in ~/Pictures. Runs `done` on a background thread like the Android version.
pub fn pick_photo(done: impl FnOnce(Result<Option<image::RgbaImage>, String>) + Send + 'static) {
    std::thread::spawn(move || done(newest_picture().map(|p| p.map(|i| i.to_rgba8()))));
}

fn newest_picture() -> Result<Option<image::DynamicImage>, String> {
    let dir = dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Pictures")))
        .ok_or("no Pictures folder")?;
    let newest = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
                Some("png" | "jpg" | "jpeg" | "webp")
            )
        })
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .max_by_key(|(t, _)| *t);
    match newest {
        Some((_, path)) => image::open(path).map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

pub fn launch_app(package: &str) -> Result<(), String> {
    log::info!("(desktop) would launch {package}");
    Ok(())
}

/// Development stand-in for the PackageManager: a few fake apps.
pub fn installed_apps() -> Result<Vec<crate::games::InstalledApp>, String> {
    let app = |package: &str, label: &str, is_game| crate::games::InstalledApp {
        package: package.into(),
        label: label.into(),
        is_game,
    };
    Ok(vec![
        app("com.example.puzzle", "Block Puzzle", true),
        app("com.example.racer", "Night Racer", true),
        app("com.example.cards", "Solitaire", true),
        app("com.example.emulator", "Retro Emulator", false),
        app("com.example.notes", "Notes", false),
        app("com.example.camera", "Camera", false),
    ])
}

pub fn app_icon(_package: &str, _size: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
    None
}

pub fn set_resume_hook(_hook: impl Fn() + Send + 'static) {}

/// No usage stats on the desktop.
pub fn has_usage_access() -> bool {
    false
}

pub fn open_usage_access_settings() {}

pub fn play_time(_packages: &[String]) -> Result<Option<crate::playtime::Report>, String> {
    Ok(None)
}
