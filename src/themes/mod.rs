//! Colour themes: the built-in "Gaming Hub" pair plus the themes converted
//! from mui-theme-collection (see `collection.rs` and tools/mui_themes.py).

mod collection;

use crate::ColorRoles;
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

pub const DEFAULT_DARK: &str = "gaming-hub-dark";
pub const DEFAULT_LIGHT: &str = "gaming-hub-light";

/// The app's own themes, built around the orange accent from the mock-up.
/// Keep in sync with the defaults in ui/theme/theme.slint.
const BUILTIN: &[ThemeDef] = &[
    ThemeDef {
        id: DEFAULT_DARK,
        name: "Gaming Hub",
        dark: true,
        roles: Roles {
            primary: 0xffb68a,
            on_primary: 0x522300,
            primary_container: 0xff8d28,
            on_primary_container: 0x2e1300,
            secondary_container: 0x5b4130,
            on_secondary_container: 0xffdcc7,
            surface: 0x000000,
            surface_container_lowest: 0x0a0806,
            surface_container_low: 0x15110f,
            surface_container: 0x1d1916,
            surface_container_high: 0x282320,
            surface_container_highest: 0x332d2a,
            on_surface: 0xefe0d8,
            on_surface_variant: 0xd7c3b8,
            outline: 0xa08d83,
            outline_variant: 0x52443c,
            error: 0xffb4ab,
            scrim: 0x000000,
        },
    },
    ThemeDef {
        id: DEFAULT_LIGHT,
        name: "Gaming Hub",
        dark: false,
        roles: Roles {
            primary: 0x964900,
            on_primary: 0xffffff,
            primary_container: 0xff8d28,
            on_primary_container: 0x2e1300,
            secondary_container: 0xffdcc7,
            on_secondary_container: 0x3a1d0a,
            surface: 0xfff8f5,
            surface_container_lowest: 0xffffff,
            surface_container_low: 0xfef1ea,
            surface_container: 0xf9ebe4,
            surface_container_high: 0xf3e5de,
            surface_container_highest: 0xede0d8,
            on_surface: 0x221a15,
            on_surface_variant: 0x52443c,
            outline: 0x85736a,
            outline_variant: 0xd7c3b8,
            error: 0xba1a1a,
            scrim: 0x000000,
        },
    },
];

/// Every theme: the built-in ones first, then the collection by name.
pub fn all() -> impl Iterator<Item = &'static ThemeDef> {
    BUILTIN.iter().chain(collection::THEMES.iter())
}

/// The theme with `id` if it exists and matches `dark`, else the default one.
pub fn find(id: &str, dark: bool) -> &'static ThemeDef {
    all()
        .find(|t| t.id == id && t.dark == dark)
        .unwrap_or_else(|| {
            let fallback = if dark { DEFAULT_DARK } else { DEFAULT_LIGHT };
            all().find(|t| t.id == fallback).expect("built-in theme")
        })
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
