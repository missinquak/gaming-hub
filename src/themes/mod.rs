//! Colour themes: Matugen (Material You colours generated from the wallpaper,
//! the profile picture or a picked colour) plus the themes converted from
//! mui-theme-collection (see `collection.rs` and tools/mui_themes.py).

mod collection;

use crate::ColorRoles;
use crate::settings::MatugenVariant;
use slint::Color;

/// MD3 colour roles as 0xRRGGBB. Same fields as `ColorRoles` in theme.slint.
pub struct Roles {
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub secondary_container: u32,
    pub on_secondary_container: u32,
    pub surface: u32,
    pub surface_container_lowest: u32,
    pub surface_container_low: u32,
    pub surface_container: u32,
    pub surface_container_high: u32,
    pub surface_container_highest: u32,
    pub on_surface: u32,
    pub on_surface_variant: u32,
    pub outline: u32,
    pub outline_variant: u32,
    pub error: u32,
    pub scrim: u32,
}

pub struct ThemeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    pub roles: Roles,
}

/// Id of the Matugen theme. It is first in both the dark and the light list,
/// and its colours are generated at run time (see [`matugen`]).
pub const MATUGEN: &str = "matugen";
/// Seed for Matugen when there is no wallpaper colour: the orange from the
/// original Figma mock-up.
pub const FALLBACK_SEED: u32 = 0xff8d28;

/// The themes from the collection, by name. Matugen isn't in here.
pub fn all() -> impl Iterator<Item = &'static ThemeDef> {
    collection::THEMES.iter()
}

/// The collection theme with `id` if it exists and matches `dark`.
/// `None` means Matugen (also for unknown ids, such as the old built-in
/// "gaming-hub-dark"/"gaming-hub-light", which Matugen replaced).
pub fn find(id: &str, dark: bool) -> Option<&'static ThemeDef> {
    all().find(|t| t.id == id && t.dark == dark)
}

/// Generates MD3 colour roles from a seed colour, the way matugen does it
/// (material-colors is the library matugen is built on).
pub fn matugen(seed: u32, variant: MatugenVariant, dark: bool) -> ColorRoles {
    use material_colors::{color::Argb, dynamic_color::Variant, theme::ThemeBuilder};
    let variant = match variant {
        MatugenVariant::TonalSpot => Variant::TonalSpot,
        MatugenVariant::Content => Variant::Content,
        MatugenVariant::Expressive => Variant::Expressive,
        MatugenVariant::Fidelity => Variant::Fidelity,
        MatugenVariant::FruitSalad => Variant::FruitSalad,
        MatugenVariant::Monochrome => Variant::Monochrome,
        MatugenVariant::Neutral => Variant::Neutral,
        MatugenVariant::Rainbow => Variant::Rainbow,
        MatugenVariant::Vibrant => Variant::Vibrant,
    };
    let source = Argb::new(255, (seed >> 16) as u8, (seed >> 8) as u8, seed as u8);
    let theme = ThemeBuilder::with_source(source).variant(variant).build();
    let s = if dark { &theme.schemes.dark } else { &theme.schemes.light };
    let c = |a: Argb| Color::from_rgb_u8(a.red, a.green, a.blue);
    ColorRoles {
        primary: c(s.primary),
        on_primary: c(s.on_primary),
        primary_container: c(s.primary_container),
        on_primary_container: c(s.on_primary_container),
        secondary_container: c(s.secondary_container),
        on_secondary_container: c(s.on_secondary_container),
        surface: c(s.surface),
        surface_container_lowest: c(s.surface_container_lowest),
        surface_container_low: c(s.surface_container_low),
        surface_container: c(s.surface_container),
        surface_container_high: c(s.surface_container_high),
        surface_container_highest: c(s.surface_container_highest),
        on_surface: c(s.on_surface),
        on_surface_variant: c(s.on_surface_variant),
        outline: c(s.outline),
        outline_variant: c(s.outline_variant),
        error: c(s.error),
        scrim: c(s.scrim),
    }
}

fn c(rgb: u32) -> Color {
    Color::from_argb_encoded(0xff00_0000 | rgb)
}

impl ThemeDef {
    pub fn colors(&self) -> ColorRoles {
        let r = &self.roles;
        ColorRoles {
            primary: c(r.primary),
            on_primary: c(r.on_primary),
            primary_container: c(r.primary_container),
            on_primary_container: c(r.on_primary_container),
            secondary_container: c(r.secondary_container),
            on_secondary_container: c(r.on_secondary_container),
            surface: c(r.surface),
            surface_container_lowest: c(r.surface_container_lowest),
            surface_container_low: c(r.surface_container_low),
            surface_container: c(r.surface_container),
            surface_container_high: c(r.surface_container_high),
            surface_container_highest: c(r.surface_container_highest),
            on_surface: c(r.on_surface),
            on_surface_variant: c(r.on_surface_variant),
            outline: c(r.outline),
            outline_variant: c(r.outline_variant),
            error: c(r.error),
            scrim: c(r.scrim),
        }
    }
}
