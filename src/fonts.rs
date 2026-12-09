//! A custom app font: a .ttf or .otf file the user picks with the system file
//! picker. The file is copied into app storage (`custom-font`), so it keeps
//! working if the original is deleted, and registered with Slint's font
//! collection at start-up. `Type.font-family` (ui/theme/theme.slint) then
//! names its family, and every text in the app uses it.

use slint::fontique_012::fontique;
use std::sync::Arc;

const FILE: &str = "custom-font";
/// Font files bigger than this are refused (CJK fonts are ~20 MB).
pub const MAX_BYTES: usize = 40 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum FontError {
    /// Not a TrueType or OpenType font (also .ttc collections, .woff, ...).
    NotAFont,
    TooBig,
    /// Looked like a font, but the font library couldn't read it.
    Unreadable,
}

/// Quick check of the file's signature: TrueType (0x00010000 or "true") or
/// OpenType with CFF outlines ("OTTO").
pub fn check(bytes: &[u8]) -> Result<(), FontError> {
    if bytes.len() > MAX_BYTES {
        return Err(FontError::TooBig);
    }
    match bytes.get(..4) {
        Some([0, 1, 0, 0]) | Some(b"true") | Some(b"OTTO") => Ok(()),
        _ => Err(FontError::NotAFont),
    }
}

/// Registers the font with Slint and returns its family name.
/// Must run on the UI thread (Slint's font collection is per thread).
pub fn register(bytes: Vec<u8>) -> Result<String, FontError> {
    check(&bytes)?;
    let mut collection = slint::fontique_012::shared_collection();
    let fonts = collection.register_fonts(fontique::Blob::new(Arc::new(bytes)), None);
    let (family, _) = fonts.first().ok_or(FontError::Unreadable)?;
    collection.family_name(*family).map(str::to_owned).ok_or(FontError::Unreadable)
}

pub fn save(bytes: &[u8]) -> std::io::Result<()> {
    let p = crate::storage::path(FILE);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, p)
}

pub fn load() -> Option<Vec<u8>> {
    std::fs::read(crate::storage::path(FILE)).ok()
}

pub fn remove() {
    let _ = std::fs::remove_file(crate::storage::path(FILE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        assert_eq!(check(&[0, 1, 0, 0, 9]), Ok(()));
        assert_eq!(check(b"OTTO...."), Ok(()));
        assert_eq!(check(b"true...."), Ok(()));
        assert_eq!(check(b"ttcf...."), Err(FontError::NotAFont));
        assert_eq!(check(b"wOFF...."), Err(FontError::NotAFont));
        assert_eq!(check(b"PK"), Err(FontError::NotAFont));
    }
}
