//! Game library: auto-detected games plus apps the user added by hand.
//!
//! - Detection asks the PackageManager for apps with a launcher icon and keeps
//!   the ones that declare themselves games (`ApplicationInfo.CATEGORY_GAME`,
//!   or the older `FLAG_IS_GAME`). See `MainActivity.listApps()`.
//! - The user's changes live in `library.json`: apps they added, and detected
//!   games they removed (so those don't come back on the next scan).
//! - The scan runs on a background thread at start-up and every time the app
//!   comes back to the foreground. Icons load after it, a few at a time.
//! - Play time for these games: see `playtime.rs`, refreshed after every scan.

use crate::{AppEntry, AppState, AppWindow, Game, Library};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

const FILE: &str = "library.json";
/// Icon size in pixels. Tiles are about 100 dp wide, so this stays sharp up to ~2x density.
const ICON_SIZE: u32 = 192;
/// Icons reach the UI in small batches, so the grid fills in gradually.
const ICON_BATCH: usize = 8;

/// An app with a launcher icon, as reported by the platform.
#[derive(Clone, Debug)]
pub struct InstalledApp {
    pub package: String,
    pub label: String,
    /// The app declares itself a game.
    pub is_game: bool,
}

/// What the user changed by hand. Everything else comes from detection.
#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
struct LibraryFile {
    /// Non-game apps the user added to the library.
    added: Vec<String>,
    /// Detected games the user removed from the library.
    hidden: Vec<String>,
}

impl LibraryFile {
    fn contains(&self, app: &InstalledApp) -> bool {
        if app.is_game {
            !self.hidden.contains(&app.package)
        } else {
            self.added.contains(&app.package)
        }
    }

    fn set(&mut self, app: &InstalledApp, in_library: bool) {
        let pkg = &app.package;
        self.added.retain(|p| p != pkg);
        self.hidden.retain(|p| p != pkg);
        match (app.is_game, in_library) {
            (true, false) => self.hidden.push(pkg.clone()),
            (false, true) => self.added.push(pkg.clone()),
            _ => {}
        }
    }
}

struct State {
    file: LibraryFile,
    /// Installed apps, sorted by name.
    apps: Vec<InstalledApp>,
    icons: HashMap<String, slint::Image>,
    search: String,
    games: Rc<VecModel<Game>>,
    entries: Rc<VecModel<AppEntry>>,
}

thread_local! {
    // Lives on the UI thread. Background threads reach it through the event loop.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

static SCANNING: AtomicBool = AtomicBool::new(false);

/// Wires the library into the UI and starts the first scan.
pub fn setup(ui: &AppWindow) {
    let games = Rc::new(VecModel::<Game>::default());
    let entries = Rc::new(VecModel::<AppEntry>::default());
    ui.global::<AppState>().set_games(ModelRc::from(games.clone()));
    ui.global::<Library>().set_apps(ModelRc::from(entries.clone()));
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            file: crate::storage::load_json(FILE),
            apps: Vec::new(),
            icons: HashMap::new(),
            search: String::new(),
            games,
            entries,
        })
    });

    ui.global::<AppState>().on_launch_game(|id| launch(&id));

    let lib = ui.global::<Library>();
    lib.on_set_in_library(|id, in_library| {
        with_state(|s| {
            let Some(app) = s.apps.iter().find(|a| a.package == id.as_str()).cloned() else {
                return;
            };
            s.file.set(&app, in_library);
            if let Err(e) = crate::storage::save_json(FILE, &s.file) {
                log::error!("could not save the library: {e}");
            }
            s.update_models();
        });
    });
    lib.on_search_changed(|text| {
        with_state(|s| {
            s.search = text.trim().to_lowercase();
            s.update_entries();
        });
    });

    // Rescan whenever the app comes back to the foreground.
    let weak = ui.as_weak();
    crate::platform::set_resume_hook(move || {
        let weak = weak.clone();
        let _ = slint::invoke_from_event_loop(move || scan(weak));
    });

    scan(ui.as_weak());
}

pub fn launch(package: &str) {
    if let Err(e) = crate::platform::launch_app(package) {
        log::error!("could not launch {package}: {e}");
    }
}

fn with_state(f: impl FnOnce(&mut State)) {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            f(state)
        }
    });
}

/// Lists installed apps on a background thread, then loads the missing icons.
fn scan(weak: slint::Weak<AppWindow>) {
    if SCANNING.swap(true, Ordering::AcqRel) {
        return; // already running
    }
    if let Some(ui) = weak.upgrade() {
        ui.global::<Library>().set_scanning(true);
    }
    std::thread::spawn(move || {
        let result = crate::platform::installed_apps();
        let _ = weak.clone().upgrade_in_event_loop(move |ui| {
            let mut missing = Vec::new();
            match result {
                Ok(mut apps) => {
                    apps.sort_by_cached_key(|a| a.label.to_lowercase());
                    with_state(|s| {
                        missing = apps
                            .iter()
                            .filter(|a| !s.icons.contains_key(&a.package))
                            .map(|a| a.package.clone())
                            .collect();
                        s.apps = apps;
                        s.update_models();
                    });
                }
                Err(e) => log::error!("could not list installed apps: {e}"),
            }
            crate::playtime::refresh(&ui);
            let lib = ui.global::<Library>();
            lib.set_loaded(true);
            if missing.is_empty() {
                lib.set_scanning(false);
                SCANNING.store(false, Ordering::Release);
            } else {
                load_icons(weak, missing);
            }
        });
    });
}

fn load_icons(weak: slint::Weak<AppWindow>, packages: Vec<String>) {
    std::thread::spawn(move || {
        for chunk in packages.chunks(ICON_BATCH) {
            let batch: Vec<_> = chunk
                .iter()
                .filter_map(|p| Some((p.clone(), crate::platform::app_icon(p, ICON_SIZE)?)))
                .collect();
            let _ = weak.upgrade_in_event_loop(move |_| {
                with_state(|s| {
                    for (pkg, pixels) in batch {
                        s.icons.insert(pkg, slint::Image::from_rgba8_premultiplied(pixels));
                    }
                    s.refresh_icons();
                });
            });
        }
        let _ = weak.upgrade_in_event_loop(|ui| {
            ui.global::<Library>().set_scanning(false);
            // "Most played" copies the game icons, so refresh it now that they're in.
            crate::playtime::refresh(&ui);
        });
        SCANNING.store(false, Ordering::Release);
    });
}

impl State {
    fn icon(&self, pkg: &str) -> slint::Image {
        self.icons.get(pkg).cloned().unwrap_or_default()
    }

    fn update_models(&mut self) {
        let games: Vec<Game> = self
            .apps
            .iter()
            .filter(|a| self.file.contains(a))
            .map(|a| Game {
                id: a.package.as_str().into(),
                name: a.label.as_str().into(),
                icon: self.icon(&a.package),
                minutes_played: 0,
            })
            .collect();
        // Skip no-op updates, so a rescan doesn't rebuild the grid.
        let ids: Vec<SharedString> = games.iter().map(|g| g.id.clone()).collect();
        if !same_ids(&self.games, &ids, |g| &g.id) {
            self.games.set_vec(games);
        }
        self.update_entries();
    }

    /// The list in the "Add games" sheet: every app matching the search text,
    /// by name. (Not library-first: rows would jump around while toggling.)
    fn update_entries(&mut self) {
        let entries: Vec<AppEntry> = self
            .apps
            .iter()
            .filter(|a| {
                self.search.is_empty()
                    || a.label.to_lowercase().contains(&self.search)
                    || a.package.to_lowercase().contains(&self.search)
            })
            .map(|a| AppEntry {
                id: a.package.as_str().into(),
                name: a.label.as_str().into(),
                icon: self.icon(&a.package),
                in_library: self.file.contains(a),
                is_game: a.is_game,
            })
            .collect();
        let ids: Vec<SharedString> = entries.iter().map(|e| e.id.clone()).collect();
        if same_ids(&self.entries, &ids, |e| &e.id) {
            // Same rows: update in place, so the list keeps its scroll position.
            for (i, e) in entries.into_iter().enumerate() {
                if self.entries.row_data(i).as_ref() != Some(&e) {
                    self.entries.set_row_data(i, e);
                }
            }
        } else {
            self.entries.set_vec(entries);
        }
    }

    /// Fills in icons that arrived after the models were built.
    fn refresh_icons(&mut self) {
        for i in 0..self.games.row_count() {
            let Some(mut g) = self.games.row_data(i) else { continue };
            if g.icon.size().width == 0 {
                if let Some(icon) = self.icons.get(g.id.as_str()) {
                    g.icon = icon.clone();
                    self.games.set_row_data(i, g);
                }
            }
        }
        for i in 0..self.entries.row_count() {
            let Some(mut e) = self.entries.row_data(i) else { continue };
            if e.icon.size().width == 0 {
                if let Some(icon) = self.icons.get(e.id.as_str()) {
                    e.icon = icon.clone();
                    self.entries.set_row_data(i, e);
                }
            }
        }
    }
}

/// True when the model's rows have exactly these ids, in this order.
fn same_ids<T: Clone + 'static>(
    model: &VecModel<T>,
    ids: &[SharedString],
    id: impl Fn(&T) -> &SharedString,
) -> bool {
    model.row_count() == ids.len()
        && ids.iter().enumerate().all(|(i, want)| model.row_data(i).is_some_and(|r| id(&r) == want))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(pkg: &str, is_game: bool) -> InstalledApp {
        InstalledApp { package: pkg.into(), label: pkg.into(), is_game }
    }

    #[test]
    fn detected_games_stay_until_removed() {
        let mut f = LibraryFile::default();
        let game = app("g", true);
        assert!(f.contains(&game));
        f.set(&game, false);
        assert!(!f.contains(&game));
        assert_eq!(f.hidden, vec!["g".to_string()]);
        f.set(&game, true);
        assert!(f.contains(&game));
        assert!(f.hidden.is_empty() && f.added.is_empty());
    }

    #[test]
    fn other_apps_stay_out_until_added() {
        let mut f = LibraryFile::default();
        let other = app("a", false);
        assert!(!f.contains(&other));
        f.set(&other, true);
        assert!(f.contains(&other));
        f.set(&other, false);
        assert!(!f.contains(&other));
        assert!(f.hidden.is_empty() && f.added.is_empty());
    }
}
