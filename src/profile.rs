//! The local profile: a nickname and a picture. Stored in `profile.json`;
//! a picked photo is copied to `avatar.png` in app-private storage, so it
//! survives the original being deleted from the gallery.

use image::{imageops::FilterType, RgbaImage};
use serde::{Deserialize, Serialize};

const FILE: &str = "profile.json";
const PHOTO: &str = "avatar.png";
/// A photo picked in the editor but not saved yet.
const PENDING_PHOTO: &str = "avatar-pending.png";
/// Size of the stored profile photo, in pixels.
pub const PHOTO_SIZE: u32 = 512;
pub const NICKNAME_MAX_CHARS: usize = 24;
/// Number of entries in `Icons.avatars` (ui/theme/icons.slint).
pub const AVATAR_ICON_COUNT: i32 = 53;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Avatar {
    /// Built-in icon on one of the accent colours. `index` is the colour,
    /// `icon` is the position in `Icons.avatars` (missing in old profiles,
    /// which used the character icon, now icon 0).
    Builtin {
        index: u8,
        #[serde(default)]
        icon: u8,
    },
    /// The photo stored in `avatar.png`.
    Photo,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub nickname: String,
    pub avatar: Avatar,
    /// Frame around the picture: 0 = none, 1..=FRAME_COUNT = a style
    /// (see `AvatarFrame` in ui/components/avatar.slint).
    pub frame: u8,
}

/// Number of frame styles.
pub const FRAME_COUNT: i32 = 5;

impl Default for Profile {
    fn default() -> Self {
        Self { nickname: String::new(), avatar: Avatar::Builtin { index: 4, icon: 0 }, frame: 0 }
    }
}

impl Profile {
    pub fn load() -> Self {
        let mut p: Profile = crate::storage::load_json(FILE);
        // If the stored photo went missing, fall back to the default icon.
        if p.avatar == Avatar::Photo && !crate::storage::path(PHOTO).exists() {
            p.avatar = Profile::default().avatar;
        }
        p
    }

    pub fn save(&self) {
        if let Err(e) = crate::storage::save_json(FILE, self) {
            log::error!("could not save profile: {e}");
        }
    }
}

pub fn clean_nickname(raw: &str) -> String {
    raw.trim().chars().filter(|c| !c.is_control()).take(NICKNAME_MAX_CHARS).collect()
}

/// Cuts the square the user chose in the crop screen (in image pixels) and
/// scales it to [`PHOTO_SIZE`]. Out-of-range values are clamped.
pub fn crop_photo(img: &RgbaImage, x: f32, y: f32, size: f32) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    let side = (size.round() as u32).clamp(1, w.min(h));
    let x = (x.round().max(0.0) as u32).min(w - side);
    let y = (y.round().max(0.0) as u32).min(h - side);
    let cropped = image::imageops::crop_imm(img, x, y, side, side).to_image();
    if side == PHOTO_SIZE {
        cropped
    } else {
        image::imageops::resize(&cropped, PHOTO_SIZE, PHOTO_SIZE, FilterType::Lanczos3)
    }
}

pub fn save_pending_photo(img: &RgbaImage) -> Result<(), String> {
    let p = crate::storage::path(PENDING_PHOTO);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    img.save_with_format(&p, image::ImageFormat::Png).map_err(|e| e.to_string())
}

pub fn has_pending_photo() -> bool {
    crate::storage::path(PENDING_PHOTO).exists()
}

/// Makes the pending photo the profile photo.
pub fn commit_pending_photo() -> Result<(), String> {
    std::fs::rename(crate::storage::path(PENDING_PHOTO), crate::storage::path(PHOTO))
        .map_err(|e| e.to_string())
}

pub fn discard_pending_photo() {
    let _ = std::fs::remove_file(crate::storage::path(PENDING_PHOTO));
}

pub fn load_photo() -> Option<RgbaImage> {
    image::open(crate::storage::path(PHOTO)).ok().map(|i| i.to_rgba8())
}

pub fn to_slint_image(img: &RgbaImage) -> slint::Image {
    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        img.as_raw(),
        img.width(),
        img.height(),
    );
    slint::Image::from_rgba8(buffer)
}

impl Profile {
    pub fn default_builtin() -> i32 {
        match Profile::default().avatar {
            Avatar::Builtin { index, .. } => index as i32,
            Avatar::Photo => 0,
        }
    }
}

// ---------- Avatar glow ----------

use material_colors::{
    color::Argb,
    quantize::{Quantizer, QuantizerCelebi},
    score::Score,
    theme::ThemeBuilder,
};

/// The colour a photo would give a Material You theme: the same quantizer
/// and scoring that matugen (and Android's wallpaper colours) use.
pub fn photo_source_color(img: &RgbaImage) -> slint::Color {
    // Quantizing is quadratic-ish in pixels; 64x64 keeps it to a few ms.
    let small = image::imageops::resize(img, 64, 64, FilterType::Triangle);
    let pixels: Vec<Argb> = small
        .pixels()
        .filter(|p| p.0[3] == 255)
        .map(|p| Argb::new(255, p.0[0], p.0[1], p.0[2]))
        .collect();
    if pixels.is_empty() {
        return slint::Color::from_rgb_u8(0x42, 0x85, 0xf4);
    }
    let result = QuantizerCelebi::quantize(&pixels, 128);
    let c = Score::score(&result.color_to_count, None, None, None)[0];
    slint::Color::from_rgb_u8(c.red, c.green, c.blue)
}

/// The Material You `primary` colour for `source`, in the dark and the light scheme.
pub fn glow_colors(source: slint::Color) -> (slint::Color, slint::Color) {
    let theme = ThemeBuilder::with_source(Argb::new(255, source.red(), source.green(), source.blue())).build();
    let c = |a: Argb| slint::Color::from_rgb_u8(a.red, a.green, a.blue);
    (c(theme.schemes.dark.primary), c(theme.schemes.light.primary))
}

