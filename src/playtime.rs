//! Play-time tracking: how long each library game was in the foreground.
//!
//! The numbers come from Android's usage data (`UsageStatsManager`, see
//! `MainActivity.playTime`), which needs the "Usage access" special permission.
//! The Settings page sends the user there when they turn tracking on, and the
//! state is checked again every time the app resumes.
//!
//! - Days (this week, last 30 days) come from Android's "opened / closed"
//!   events, clipped to each day, so they're exact. Android only keeps those
//!   events for a while, so the app also keeps its own daily record in
//!   `playtime.json` (`History`). Days before that record starts are unknown,
//!   and the UI then says "Since <date>" instead of "Last 30 days".
//! - Last year comes from Android's monthly and yearly usage totals, which
//!   don't line up with the year, so it's an estimate (see
//!   `MainActivity.playTime`); or the app's own record if that's larger.

use crate::{AppState, AppWindow, Game};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

const FILE: &str = "playtime.json";
/// Games shown in "Most played".
const TOP_GAMES: usize = 5;
/// Days before today in a report. Must match `MainActivity.WINDOW`.
const WINDOW: usize = 30;
/// Days in "Last 30 days", today included.
const MONTH: i64 = 30;
/// How long the app keeps its own daily record.
const KEEP_DAYS: i64 = 800;

/// Play time for some packages, as `MainActivity.playTime` reports it.
#[derive(Debug, Default)]
pub struct Report {
    /// Local day number (days since 1970-01-01) of the first day.
    pub first_day: i64,
    /// Index of the first day the events cover fully.
    pub covered: usize,
    /// Index of this week's Monday.
    pub week_start: usize,
    /// Same order as the packages asked for.
    pub apps: Vec<AppUsage>,
}

#[derive(Debug, Default)]
pub struct AppUsage {
    /// Milliseconds on each of the `WINDOW + 1` days, today last.
    pub days_ms: Vec<u64>,
    /// The last 365 days, estimated from Android's monthly and yearly totals.
    pub year_ms: u64,
}

impl Report {
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn parse(v: &[i64], packages: usize) -> Result<Self, String> {
        let days = WINDOW + 1;
        let stride = days + 1;
        if v.len() != 3 + packages * stride {
            return Err(format!("unexpected play-time data ({} numbers)", v.len()));
        }
        let ms = |x: i64| x.max(0) as u64;
        Ok(Report {
            first_day: v[0],
            covered: (v[1].max(0) as usize).min(days),
            week_start: (v[2].max(0) as usize).min(WINDOW),
            apps: v[3..]
                .chunks_exact(stride)
                .map(|c| AppUsage {
                    days_ms: c[..days].iter().map(|&x| ms(x)).collect(),
                    year_ms: ms(c[days]),
                })
                .collect(),
        })
    }

    fn today(&self) -> i64 {
        self.first_day + WINDOW as i64
    }
}

/// The app's own record of daily play time, kept because Android drops old events.
#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
struct History {
    /// First local day the record covers fully.
    since: Option<i64>,
    /// Local day -> package -> milliseconds.
    days: BTreeMap<i64, BTreeMap<String, u64>>,
}

impl History {
    fn merge(&mut self, ids: &[String], r: &Report) {
        for d in 0..=WINDOW {
            let day = r.first_day + d as i64;
            let entry = self.days.entry(day).or_default();
            for (id, app) in ids.iter().zip(&r.apps) {
                let ms = app.days_ms.get(d).copied().unwrap_or(0);
                if d >= r.covered {
                    // Fully covered by events: they are the truth.
                    if ms > 0 {
                        entry.insert(id.clone(), ms);
                    } else {
                        entry.remove(id);
                    }
                } else if ms > 0 {
                    // Partly covered: never lower what was recorded before.
                    let e = entry.entry(id.clone()).or_insert(0);
                    *e = (*e).max(ms);
                }
            }
        }
        let today = r.today();
        self.days.retain(|&d, m| !m.is_empty() && d > today - KEEP_DAYS);
        let start = r.first_day + r.covered as i64;
        self.since = Some(self.since.map_or(start, |s| s.min(start)));
    }

    fn day_ms(&self, id: &str, day: i64) -> u64 {
        self.days.get(&day).and_then(|m| m.get(id)).copied().unwrap_or(0)
    }
}

thread_local! {
    // UI thread only.
    static HISTORY: RefCell<Option<History>> = const { RefCell::new(None) };
}

static REFRESHING: AtomicBool = AtomicBool::new(false);

pub fn setup(ui: &AppWindow) {
    let state = ui.global::<AppState>();
    state.set_usage_access(crate::platform::has_usage_access());
    state.on_request_usage_access(crate::platform::open_usage_access_settings);
}

/// Re-reads play time for the games in the library. Call on the UI thread.
pub fn refresh(ui: &AppWindow) {
    let state = ui.global::<AppState>();
    let access = crate::platform::has_usage_access();
    state.set_usage_access(access);
    if !(access && state.get_playtime_tracking()) {
        clear(ui);
        return;
    }
    if REFRESHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let ids: Vec<String> = state.get_games().iter().map(|g| g.id.to_string()).collect();
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = crate::platform::play_time(&ids);
        REFRESHING.store(false, Ordering::Release);
        let _ = weak.upgrade_in_event_loop(move |ui| match result {
            Ok(Some(report)) => show(&ui, &ids, &report),
            Ok(None) => ui.global::<AppState>().set_usage_access(false),
            Err(e) => log::error!("could not read play time: {e}"),
        });
    });
}

fn minutes(ms: u64) -> i32 {
    (ms / 60_000).min(i32::MAX as u64) as i32
}

fn clear(ui: &AppWindow) {
    let state = ui.global::<AppState>();
    state.set_week_minutes(ModelRc::new(VecModel::from(vec![0; 7])));
    state.set_week_total_minutes(0);
    state.set_week_max_minutes(60);
    state.set_top_games(ModelRc::default());
    state.set_last_year_games(ModelRc::default());
    state.set_month_since("".into());
}

fn show(ui: &AppWindow, ids: &[String], report: &Report) {
    HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        let history = h.get_or_insert_with(|| crate::storage::load_json(FILE));
        history.merge(ids, report);
        if let Err(e) = crate::storage::save_json(FILE, &*history) {
            log::error!("could not save play time: {e}");
        }
        show_history(ui, ids, report, history);
    });
}

fn show_history(ui: &AppWindow, ids: &[String], report: &Report, history: &History) {
    let state = ui.global::<AppState>();
    let today = report.today();

    // This week, Monday first.
    let monday = report.first_day + report.week_start as i64;
    let week: Vec<i32> = (0..7)
        .map(|d| minutes(ids.iter().map(|id| history.day_ms(id, monday + d)).sum()))
        .collect();
    let total: i32 = week.iter().sum();
    let max = week.iter().copied().max().unwrap_or(0);
    state.set_week_minutes(ModelRc::new(VecModel::from(week)));
    state.set_week_total_minutes(total);
    // At least an hour, so a few minutes don't fill the chart.
    state.set_week_max_minutes(max.max(60));

    // Last 30 days, or less if the record doesn't reach back that far.
    let month_start = today - MONTH + 1;
    let since = history.since.unwrap_or(today).max(month_start);
    state.set_month_since(if since > month_start { short_date(since).into() } else { "".into() });

    // Rows with names and icons from the library.
    let games = state.get_games();
    let rows = |value: &dyn Fn(usize, &str) -> u64, limit: usize| -> ModelRc<Game> {
        let mut rows: Vec<Game> = ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let m = minutes(value(i, id));
                if m == 0 {
                    return None;
                }
                let mut g = games.iter().find(|g| g.id.as_str() == id)?;
                g.minutes_played = m;
                Some(g)
            })
            .collect();
        rows.sort_by(|a, b| b.minutes_played.cmp(&a.minutes_played));
        rows.truncate(limit);
        ModelRc::new(VecModel::from(rows))
    };
    state.set_top_games(rows(
        &|_, id| (month_start..=today).map(|d| history.day_ms(id, d)).sum(),
        TOP_GAMES,
    ));
    let year_start = today - 364;
    state.set_last_year_games(rows(
        &|i, id| {
            let recorded = (year_start..=today).map(|d| history.day_ms(id, d)).sum::<u64>();
            report.apps.get(i).map_or(0, |a| a.year_ms).max(recorded)
        },
        usize::MAX,
    ));
}

/// "6.12." for a local day number.
fn short_date(day: i64) -> String {
    // Howard Hinnant's civil_from_days.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let _ = era;
    format!("{d}.{m}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(short_date(0), "1.1.");
        assert_eq!(short_date(20_428), "6.12."); // 2025-12-06
    }

    fn report(first_day: i64, covered: usize, ms_today: u64) -> Report {
        let mut days_ms = vec![0; WINDOW + 1];
        days_ms[WINDOW] = ms_today;
        Report { first_day, covered, week_start: 0, apps: vec![AppUsage { days_ms, year_ms: 0 }] }
    }

    #[test]
    fn history_keeps_old_days_and_trusts_covered_ones() {
        let ids = vec!["g".to_string()];
        let mut h = History::default();
        h.merge(&ids, &report(100, 25, 60_000));
        assert_eq!(h.since, Some(125));
        assert_eq!(h.day_ms("g", 130), 60_000);
        // Ten days later the events no longer reach day 130, but the record does.
        h.merge(&ids, &report(110, 28, 0));
        assert_eq!(h.day_ms("g", 130), 60_000);
        assert_eq!(h.since, Some(125));
        assert_eq!(h.days.len(), 1);
    }
}
