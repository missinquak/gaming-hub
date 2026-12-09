//! Gaming Hub: a minimal game launcher for Android.

slint::include_modules!();

mod app;
mod fonts;
mod games;
mod i18n;
mod platform;
mod playtime;
mod profile;
mod settings;
mod storage;
mod themes;

/// Android entry point (NativeActivity).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android_app: slint::android::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("GamingHub"),
    );
    platform::android::init(android_app.clone());
    platform::android::register_natives();
    // The listener lets the game library rescan when the app comes back to the foreground.
    slint::android::init_with_event_listener(android_app, platform::android::on_event)
        .expect("failed to start the Slint Android backend");
    if let Err(e) = app::run() {
        log::error!("Gaming Hub stopped with an error: {e}");
    }
}

/// Desktop entry point, used for development only.
#[cfg(not(target_os = "android"))]
pub fn run_desktop() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    if let Err(e) = app::run() {
        eprintln!("Gaming Hub stopped with an error: {e}");
    }
}
