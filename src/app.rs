//! Builds the window and wires the UI to settings, profile and the photo picker.

use crate::profile::{self, Avatar, Profile};
use crate::settings::{AnimationStyle, Language, Settings, ThemeMode};
use crate::{AppState, AppWindow, AvatarKind, Game, MotionSettings, Theme, ThemeInfo};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

struct Data {
    settings: Settings,
    profile: Profile,
}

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
    show_themes(&ui, &settings);

    // Profile -> UI
    show_profile(&ui, &profile);

    // Library: detected games plus manually added apps (src/games.rs).
    crate::games::setup(&ui);
    crate::playtime::setup(&ui);
    state.set_top_games(ModelRc::new(VecModel::<Game>::default()));

    let data = Rc::new(RefCell::new(Data { settings, profile }));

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
            let Some(t) = crate::themes::all().filter(|t| t.dark == dark).nth(index as usize) else { return };
            let theme = ui.global::<Theme>();
            let mut d = data.borrow_mut();
            if dark {
                theme.set_dark_colors(t.colors());
                d.settings.dark_theme = t.id.into();
            } else {
                theme.set_light_colors(t.colors());
                d.settings.light_theme = t.id.into();
            }
            d.settings.save();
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
            profile::discard_pending_photo();
            d.profile.save();
            show_profile(&ui, &d.profile);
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

/// Fills the theme lists and applies the chosen light and dark themes.
fn show_themes(ui: &AppWindow, settings: &Settings) {
    let state = ui.global::<AppState>();
    let theme = ui.global::<Theme>();
    theme.set_mode(settings.theme_mode.index());
    for dark in [true, false] {
        let chosen = crate::themes::find(if dark { &settings.dark_theme } else { &settings.light_theme }, dark);
        let list: Vec<ThemeInfo> = crate::themes::all()
            .filter(|t| t.dark == dark)
            .map(|t| ThemeInfo { name: t.name.into(), colors: t.colors() })
            .collect();
        let index = crate::themes::all().filter(|t| t.dark == dark).position(|t| t.id == chosen.id).unwrap_or(0) as i32;
        let model = ModelRc::new(VecModel::from(list));
        if dark {
            state.set_dark_themes(model);
            state.set_dark_theme(index);
            theme.set_dark_colors(chosen.colors());
        } else {
            state.set_light_themes(model);
            state.set_light_theme(index);
            theme.set_light_colors(chosen.colors());
        }
    }
}

fn show_profile(ui: &AppWindow, p: &Profile) {
    let state = ui.global::<AppState>();
    state.set_nickname(p.nickname.clone().into());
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
}

