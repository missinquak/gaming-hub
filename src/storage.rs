//! Small helpers for app-private files (Android: the app's internal storage).

use serde::{de::DeserializeOwned, Serialize};
use std::path::PathBuf;

pub fn path(name: &str) -> PathBuf {
    crate::platform::data_dir().join(name)
}

/// Reads a JSON file, falling back to defaults when it's missing or broken.
pub fn load_json<T: DeserializeOwned + Default>(name: &str) -> T {
    let p = path(name);
    match std::fs::read(&p) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("{} is unreadable, using defaults: {e}", p.display());
            T::default()
        }),
        Err(_) => T::default(),
    }
}

/// Writes a JSON file atomically (write to a temp file, then rename).
pub fn save_json<T: Serialize>(name: &str, value: &T) -> std::io::Result<()> {
    let p = path(name);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(tmp, p)
}
