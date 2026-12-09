//! Builds the window and wires the UI to settings, profile and the photo picker.

use crate::profile::{self, Avatar, Profile};
use crate::settings::{AnimationStyle, Language, MatugenSource, MatugenVariant, Settings, ThemeMode};
use crate::{AppState, AppWindow, AvatarKind, Game, MotionSettings, Theme, ThemeInfo, Type};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

struct Data {
    settings: Settings,
    profile: Profile,
    /// The profile picture's colour (0xRRGGBB), a Matugen seed.
    avatar_seed: u32,
    /// The theme pickers' lists. Row 0 is Matugen, updated in place.
    dark_list: Rc<VecModel<ThemeInfo>>,
    light_list: Rc<VecModel<ThemeInfo>>,
}

/// Colours offered as Matugen seeds when the source is "Colour".
const MATUGEN_COLORS: [u32; 12] = [
    0xff8d28, 0xff383c, 0xff2d92, 0xaf52de, 0x5856d6, 0x0088ff, 0x00c0e8, 0x00c8b3, 0x34c759, 0xffcc00,
    0xa2845e, 0x8e8e93,
];

pub fn run() -> Result<(), slint::PlatformError> {
    let settings = Settings::load();
    let profile = Profile::load();

    let ui = AppWindow::new()?;
    crate::i18n::apply(settings.language);

    let state = ui.global::<AppState>();
    state.set_version(env!("CARGO_PKG_VERSION").into());

    // Settings -> UI
    state.set_language(settings.language.index());
    state.set_playtime_tracking(settings.playtime_tracking);
    state.set_navbar_scale(settings.navbar_scale as f32 / 100.0);
    let motion = ui.global::<MotionSettings>();
    motion.set_enabled(settings.animations);
    motion.set_style(settings.animation_style.index());

    // Profile -> UI
    let avatar_seed = show_profile(&ui, &profile);

    // Custom font, if one was imported (src/fonts.rs).
    if let Some(bytes) = crate::fonts::load() {
        match crate::fonts::register(bytes) {
            Ok(family) => show_font(&ui, &family),
            Err(e) => log::error!("could not load the custom font: {e:?}"),
        }
    }

    // Library: detected games plus manually added apps (src/games.rs).
    crate::games::setup(&ui);
    crate::playtime::setup(&ui);
    state.set_top_games(ModelRc::new(VecModel::<Game>::default()));

    let data = Rc::new(RefCell::new(Data {
        settings,
        profile,
        avatar_seed,
        dark_list: Rc::new(VecModel::default()),
        light_list: Rc::new(VecModel::default()),
    }));
    state.set_matugen_colors(ModelRc::new(VecModel::from(MATUGEN_COLORS.iter().map(|c| rgb(*c)).collect::<Vec<_>>())));
    show_themes(&ui, &data.borrow());

    // A new wallpaper while the app was in the background changes Matugen's colours.
    {
        let weak = ui.as_weak();
        crate::platform::add_resume_hook(move || {
            let _ = weak.upgrade_in_event_loop(|ui| ui.global::<AppState>().invoke_matugen_changed());
        });
    }

    // ---- Settings ----
    state.on_language_selected({
        let data = data.clone();
        move |index| {
            let mut d = data.borrow_mut();
            d.settings.language = Language::from_index(index);
            crate::i18n::apply(d.settings.language);
            d.settings.save();
        }
    });

    state.on_settings_changed({
        let data = data.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let motion = ui.global::<MotionSettings>();
            let state = ui.global::<AppState>();
            let mut d = data.borrow_mut();
            d.settings.animations = motion.get_enabled();
            d.settings.animation_style = AnimationStyle::from_index(motion.get_style());
            let tracking_changed = d.settings.playtime_tracking != state.get_playtime_tracking();
            d.settings.playtime_tracking = state.get_playtime_tracking();
            d.settings.theme_mode = ThemeMode::from_index(ui.global::<Theme>().get_mode());
            d.settings.navbar_scale = (state.get_navbar_scale() * 100.0).round() as u32;
            d.settings.save();
            drop(d);
            if tracking_changed {
                crate::playtime::refresh(&ui);
            }
        }
    });

    state.on_theme_selected({
        let data = data.clone();
        let weak = ui.as_weak();
        move |dark, index| {
            let Some(ui) = weak.upgrade() else { return };
            let id = if index <= 0 {
                crate::themes::MATUGEN
            } else {
                let Some(t) = crate::themes::all().filter(|t| t.dark == dark).nth(index as usize - 1) else { return };
                t.id
            };
            let mut d = data.borrow_mut();
            if dark {
                d.settings.dark_theme = id.into();
            } else {
                d.settings.light_theme = id.into();
            }
            d.settings.save();
            show_themes(&ui, &d);
        }
    });

    state.on_matugen_changed({
        let data = data.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let state = ui.global::<AppState>();
            let mut d = data.borrow_mut();
            let new = crate::settings::Matugen {
                source: MatugenSource::from_index(state.get_matugen_source()),
                color: MATUGEN_COLORS
                    .get(state.get_matugen_color().max(0) as usize)
                    .copied()
                    .unwrap_or(d.settings.matugen.color),
                variant: MatugenVariant::from_index(state.get_matugen_variant()),
            };
            if d.settings.matugen != new {
                d.settings.matugen = new;
                d.settings.save();
            }
            show_themes(&ui, &d);
        }
    });

    // ---- Font ----
    state.on_choose_font({
        let weak = ui.as_weak();
        move || {
            let weak = weak.clone();
            crate::platform::pick_font(move |result| {
                let bytes = match result {
                    Ok(Some((bytes, name))) => {
                        log::info!("font picked: {name} ({} bytes)", bytes.len());
                        bytes
                    }
                    Ok(None) => return, // cancelled
                    Err(e) => {
                        log::error!("font picker: {e}");
                        return;
                    }
                };
                // Check the file here, off the UI thread; register it on the UI thread.
                let checked = crate::fonts::check(&bytes);
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    let state = ui.global::<AppState>();
                    let result = checked.and_then(|_| crate::fonts::register(bytes.clone()));
                    match result {
                        Ok(family) => {
                            if let Err(e) = crate::fonts::save(&bytes) {
                                log::error!("could not store the font: {e}");
                            }
                            state.set_font_error(0);
                            show_font(&ui, &family);
                        }
                        Err(e) => state.set_font_error(match e {
                            crate::fonts::FontError::NotAFont => 1,
                            crate::fonts::FontError::TooBig => 2,
                            crate::fonts::FontError::Unreadable => 3,
                        }),
                    }
                });
            });
        }
    });

    state.on_reset_font({
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            crate::fonts::remove();
            ui.global::<AppState>().set_font_error(0);
            show_font(&ui, "");
        }
    });

    // ---- Profile editor ----
    state.on_begin_edit_profile({
        let data = data.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let state = ui.global::<AppState>();
            let d = data.borrow();
            profile::discard_pending_photo();
            state.set_draft_nickname(d.profile.nickname.clone().into());
            match d.profile.avatar {
                Avatar::Builtin { index, icon } => {
                    state.set_draft_kind(AvatarKind::Builtin);
                    state.set_draft_builtin(index as i32);
                    state.set_draft_icon(icon as i32);
                }
                Avatar::Photo => {
                    state.set_draft_kind(AvatarKind::Photo);
                    state.set_draft_builtin(Profile::default_builtin());
                    state.set_draft_icon(0);
                }
            }
            // The current photo (if any) stays selectable in the editor.
            let has_photo = state.get_avatar_kind() == AvatarKind::Photo;
            state.set_draft_has_photo(has_photo);
            state.set_draft_photo(if has_photo { state.get_avatar_photo() } else { Default::default() });
            state.set_draft_frame(d.profile.frame as i32);
        }
    });

    state.on_cancel_edit_profile(|| profile::discard_pending_photo());

    state.on_save_profile({
        let data = data.clone();
        let weak = ui.as_weak();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let state = ui.global::<AppState>();
            let mut d = data.borrow_mut();
            d.profile.nickname = profile::clean_nickname(&state.get_draft_nickname());
            d.profile.avatar = match state.get_draft_kind() {
                AvatarKind::Photo => {
                    if profile::has_pending_photo() {
                        if let Err(e) = profile::commit_pending_photo() {
                            log::error!("could not store profile photo: {e}");
                        }
                    }
                    Avatar::Photo
                }
                AvatarKind::Builtin => Avatar::Builtin {
                    index: state.get_draft_builtin().clamp(0, 6) as u8,
                    icon: state.get_draft_icon().clamp(0, profile::AVATAR_ICON_COUNT - 1) as u8,
                },
            };
            // Keep only the photo that's in use. A builtin icon keeps the old
            // photo file around harmlessly so switching back is instant.
            d.profile.frame = state.get_draft_frame().clamp(0, profile::FRAME_COUNT) as u8;
            profile::discard_pending_photo();
            d.profile.save();
            d.avatar_seed = show_profile(&ui, &d.profile);
            if d.settings.matugen.source == MatugenSource::Avatar {
                show_themes(&ui, &d);
            }
        }
    });

    // ---- Photo: system picker -> crop screen -> pending avatar ----
    // The full picked photo, kept until the crop screen is confirmed.
    let crop_source: Arc<Mutex<Option<image::RgbaImage>>> = Arc::default();

    state.on_choose_photo({
        let crop_source = crop_source.clone();
        let weak = ui.as_weak();
        move || {
            let weak = weak.clone();
            let crop_source = crop_source.clone();
            crate::platform::pick_photo(move |result| {
                let image = match result {
                    Ok(Some(img)) => img,
                    Ok(None) => return, // cancelled
                    Err(e) => {
                        log::error!("photo picker: {e}");
                        return;
                    }
                };
                let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    image.as_raw(),
                    image.width(),
                    image.height(),
                );
                if let Ok(mut c) = crop_source.lock() {
                    *c = Some(image);
                }
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.global::<AppState>().set_crop_source(slint::Image::from_rgba8(buffer));
                    ui.invoke_show_crop();
                });
            });
        }
    });

    state.on_crop_done({
        let weak = ui.as_weak();
        move |x, y, size| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(source) = crop_source.lock().ok().and_then(|mut c| c.take()) else { return };
            let photo = profile::crop_photo(&source, x, y, size);
            if let Err(e) = profile::save_pending_photo(&photo) {
                log::error!("could not store the photo: {e}");
                return;
            }
            let state = ui.global::<AppState>();
            state.set_draft_photo(profile::to_slint_image(&photo));
            state.set_draft_has_photo(true);
            state.set_draft_kind(AvatarKind::Photo);
            state.set_crop_source(Default::default());
        }
    });

    ui.run()
}

fn rgb(c: u32) -> slint::Color {
    slint::Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Fills the theme lists and applies the chosen light and dark themes.
/// Matugen (row 0 of both lists) is regenerated from its current seed.
fn show_themes(ui: &AppWindow, d: &Data) {
    let state = ui.global::<AppState>();
    let theme = ui.global::<Theme>();
    let settings = &d.settings;
    theme.set_mode(settings.theme_mode.index());

    let m = &settings.matugen;
    let wallpaper = crate::platform::wallpaper_color();
    let seed = match m.source {
        MatugenSource::Wallpaper => wallpaper.unwrap_or(crate::themes::FALLBACK_SEED),
        MatugenSource::Avatar => d.avatar_seed,
        MatugenSource::Color => m.color,
    };
    state.set_wallpaper_available(wallpaper.is_some());
    state.set_matugen_source(m.source.index());
    state.set_matugen_variant(m.variant.index());
    state.set_matugen_color(MATUGEN_COLORS.iter().position(|c| *c == m.color).unwrap_or(0) as i32);
    state.set_matugen_seed(rgb(seed));

    for dark in [true, false] {
        let matugen = crate::themes::matugen(seed, m.variant, dark);
        let list = if dark { &d.dark_list } else { &d.light_list };
        let row = ThemeInfo { name: "Matugen".into(), colors: matugen.clone() };
        if list.row_count() == 0 {
            list.push(row);
            for t in crate::themes::all().filter(|t| t.dark == dark) {
                list.push(ThemeInfo { name: t.name.into(), colors: t.colors() });
            }
        } else {
            list.set_row_data(0, row);
        }
        let chosen = crate::themes::find(if dark { &settings.dark_theme } else { &settings.light_theme }, dark);
        let index = chosen
            .and_then(|c| crate::themes::all().filter(|t| t.dark == dark).position(|t| t.id == c.id))
            .map_or(0, |i| i as i32 + 1);
        let colors = chosen.map_or(matugen, |t| t.colors());
        if dark {
            state.set_dark_themes(ModelRc::from(list.clone()));
            state.set_dark_theme(index);
            theme.set_dark_colors(colors);
        } else {
            state.set_light_themes(ModelRc::from(list.clone()));
            state.set_light_theme(index);
            theme.set_light_colors(colors);
        }
    }
}

/// Uses `family` for every text in the app ("" = the system font).
fn show_font(ui: &AppWindow, family: &str) {
    ui.global::<Type>().set_font_family(family.into());
    ui.global::<AppState>().set_font_name(family.into());
}

/// Shows the profile and returns the picture's colour (0xRRGGBB).
fn show_profile(ui: &AppWindow, p: &Profile) -> u32 {
    let state = ui.global::<AppState>();
    state.set_nickname(p.nickname.clone().into());
    state.set_avatar_frame(p.frame as i32);
    let accent = |index: i32| {
        ui.global::<Theme>().get_accents().row_data(index.max(0) as usize).unwrap_or_default()
    };
    // The glow behind the avatar uses the Material You primary colour of the
    // photo, or of the built-in icon's accent colour.
    let source = match p.avatar {
        Avatar::Builtin { index, icon } => {
            state.set_avatar_kind(AvatarKind::Builtin);
            state.set_avatar_builtin(index as i32);
            state.set_avatar_icon((icon as i32).min(profile::AVATAR_ICON_COUNT - 1));
            accent(index as i32)
        }
        Avatar::Photo => match profile::load_photo() {
            Some(img) => {
                state.set_avatar_kind(AvatarKind::Photo);
                state.set_avatar_photo(profile::to_slint_image(&img));
                profile::photo_source_color(&img)
            }
            None => {
                state.set_avatar_kind(AvatarKind::Builtin);
                state.set_avatar_builtin(Profile::default_builtin());
                state.set_avatar_icon(0);
                accent(Profile::default_builtin())
            }
        },
    };
    let (dark, light) = profile::glow_colors(source);
    state.set_avatar_glow_dark(dark);
    state.set_avatar_glow_light(light);
    source.as_argb_encoded() & 0xff_ffff
}

