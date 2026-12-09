//! Android implementation, talking to the Java APIs through JNI.

use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM, NativeMethod};
use slint::android::AndroidApp;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static APP: OnceLock<AndroidApp> = OnceLock::new();

pub fn init(app: AndroidApp) {
    let _ = APP.set(app);
}

fn app() -> &'static AndroidApp {
    APP.get().expect("platform::android::init was not called")
}

/// Runs `f` with a JNI environment and the activity object. Works from any thread.
fn with_env<R>(
    f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>,
) -> Result<R, String> {
    let app = app();
    // SAFETY: both pointers come from android-activity and stay valid for the app's lifetime.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    let result = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    result.map_err(|e| e.to_string())
}

pub fn data_dir() -> PathBuf {
    app()
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp/gaming-hub"))
}

/// Two-letter code of the system language, e.g. "cs".
pub fn system_language() -> Option<String> {
    with_env(|env, _| {
        let locale = env
            .call_static_method("java/util/Locale", "getDefault", "()Ljava/util/Locale;", &[])?
            .l()?;
        let lang = env.call_method(&locale, "getLanguage", "()Ljava/lang/String;", &[])?.l()?;
        let lang: String = env.get_string(&JString::from(lang))?.into();
        Ok(lang)
    })
    .ok()
}

// ---------- Photo picker ----------
//
// The system photo picker is opened by `MainActivity.pickPhoto()` (Java, see
// android/java). Its result comes back through `nativeOnPhotoPicked`, which we
// register on the activity class at start-up.

type PhotoCallback = Box<dyn FnOnce(Result<Option<image::RgbaImage>, String>) + Send>;
static PHOTO_CALLBACK: Mutex<Option<PhotoCallback>> = Mutex::new(None);

/// Registers the native methods `MainActivity` calls. Call once at start-up.
pub fn register_natives() {
    let r = with_env(|env, activity| {
        let class = env.get_object_class(activity)?;
        env.register_native_methods(
            &class,
            &[
                NativeMethod {
                    name: "nativeOnPhotoPicked".into(),
                    sig: "([B)V".into(),
                    fn_ptr: native_on_photo_picked as *mut c_void,
                },
                NativeMethod {
                    name: "nativeOnFontPicked".into(),
                    sig: "([BLjava/lang/String;)V".into(),
                    fn_ptr: native_on_font_picked as *mut c_void,
                },
            ],
        )
    });
    if let Err(e) = r {
        log::error!("could not register native methods: {e}");
    }
}

extern "system" fn native_on_photo_picked(env: JNIEnv, _class: JClass, data: JByteArray) {
    let Some(callback) = PHOTO_CALLBACK.lock().ok().and_then(|mut c| c.take()) else {
        return;
    };
    if data.is_null() {
        callback(Ok(None)); // cancelled
        return;
    }
    let result = env
        .convert_byte_array(&data)
        .map_err(|e| e.to_string())
        .and_then(|bytes| image::load_from_memory(&bytes).map_err(|e| e.to_string()))
        .map(|img| Some(img.to_rgba8()));
    callback(result);
}

/// Opens the system photo picker. `done` runs on a background thread with the
/// picked image, `Ok(None)` if the user cancelled.
pub fn pick_photo(done: impl FnOnce(Result<Option<image::RgbaImage>, String>) + Send + 'static) {
    if let Ok(mut c) = PHOTO_CALLBACK.lock() {
        *c = Some(Box::new(done));
    }
    let r = with_env(|env, activity| {
        env.call_method(activity, "pickPhoto", "()V", &[])?;
        Ok(())
    });
    if let Err(e) = r {
        if let Some(cb) = PHOTO_CALLBACK.lock().ok().and_then(|mut c| c.take()) {
            cb(Err(format!("could not open the photo picker: {e}")));
        }
    }
}

// ---------- Font picker ----------
//
// `MainActivity.pickFont()` opens the system file picker; the file's bytes and
// display name come back through `nativeOnFontPicked`.

type FontCallback = Box<dyn FnOnce(Result<Option<(Vec<u8>, String)>, String>) + Send>;
static FONT_CALLBACK: Mutex<Option<FontCallback>> = Mutex::new(None);

extern "system" fn native_on_font_picked(mut env: JNIEnv, _class: JClass, data: JByteArray, name: JString) {
    let Some(callback) = FONT_CALLBACK.lock().ok().and_then(|mut c| c.take()) else {
        return;
    };
    if data.is_null() {
        callback(Ok(None)); // cancelled
        return;
    }
    let name: String = if name.is_null() {
        String::new()
    } else {
        env.get_string(&name).map(Into::into).unwrap_or_default()
    };
    callback(env.convert_byte_array(&data).map(|bytes| Some((bytes, name))).map_err(|e| e.to_string()));
}

/// Opens the system file picker for a .ttf or .otf file. `done` runs on a
/// background thread with the file's bytes and name, `Ok(None)` if cancelled.
pub fn pick_font(done: impl FnOnce(Result<Option<(Vec<u8>, String)>, String>) + Send + 'static) {
    if let Ok(mut c) = FONT_CALLBACK.lock() {
        *c = Some(Box::new(done));
    }
    let r = with_env(|env, activity| {
        env.call_method(activity, "pickFont", "()V", &[])?;
        Ok(())
    });
    if let Err(e) = r {
        if let Some(cb) = FONT_CALLBACK.lock().ok().and_then(|mut c| c.take()) {
            cb(Err(format!("could not open the file picker: {e}")));
        }
    }
}

// ---------- Wallpaper colour ----------

/// The home screen wallpaper's main colour as 0xRRGGBB (Android's
/// WallpaperColors, no permission needed), if Android reports one.
pub fn wallpaper_color() -> Option<u32> {
    let argb = with_env(|env, activity| env.call_method(activity, "wallpaperColor", "()I", &[])?.i()).ok()?;
    // 0 means "unknown" (fully transparent black never is a wallpaper colour).
    (argb != 0).then_some(argb as u32 & 0xff_ffff)
}

// ---------- Games ----------

/// Every app with a launcher icon (except ourselves), straight from the
/// PackageManager via `MainActivity.listApps()`. Slow-ish: call it off the UI thread.
pub fn installed_apps() -> Result<Vec<crate::games::InstalledApp>, String> {
    let flat = with_env(|env, activity| {
        let array = env.call_method(activity, "listApps", "()[Ljava/lang/String;", &[])?.l()?;
        let array = JObjectArray::from(array);
        let len = env.get_array_length(&array)?;
        let mut out = Vec::with_capacity(len as usize);
        for i in 0..len {
            let item = env.get_object_array_element(&array, i)?;
            let text: String = env.get_string(&JString::from(item))?.into();
            out.push(text);
        }
        Ok(out)
    })?;
    Ok(flat
        .chunks_exact(3)
        .map(|t| crate::games::InstalledApp {
            package: t[0].clone(),
            label: t[1].clone(),
            is_game: t[2] == "1",
        })
        .collect())
}

/// The app's icon, `size` x `size` premultiplied RGBA. Call it off the UI thread.
pub fn app_icon(package: &str, size: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
    let bytes = with_env(|env, activity| {
        let pkg = env.new_string(package)?;
        let data = env
            .call_method(activity, "appIcon", "(Ljava/lang/String;I)[B", &[JValue::Object(&pkg), JValue::Int(size as i32)])?
            .l()?;
        if data.is_null() {
            return Ok(None);
        }
        env.convert_byte_array(&JByteArray::from(data)).map(Some)
    })
    .ok()??;
    if bytes.len() != (size * size * 4) as usize {
        return None;
    }
    Some(slint::SharedPixelBuffer::clone_from_slice(&bytes, size, size))
}

// Called whenever the activity resumes (start-up, back from a game, back from
// the system), so the library notices games installed or removed meanwhile,
// and Matugen notices a new wallpaper.
type Hook = Box<dyn Fn() + Send>;
static RESUME_HOOKS: Mutex<Vec<Hook>> = Mutex::new(Vec::new());

pub fn add_resume_hook(hook: impl Fn() + Send + 'static) {
    if let Ok(mut h) = RESUME_HOOKS.lock() {
        h.push(Box::new(hook));
    }
}

/// Activity events, passed in by `slint::android::init_with_event_listener`.
pub fn on_event(event: &slint::android::android_activity::PollEvent<'_>) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    if let PollEvent::Main(MainEvent::Resume { .. }) = event {
        if let Ok(hooks) = RESUME_HOOKS.lock() {
            for hook in hooks.iter() {
                hook();
            }
        }
    }
}

/// Starts another app by package name (used to launch games).
pub fn launch_app(package: &str) -> Result<(), String> {
    with_env(|env, activity| {
        let pm = env
            .call_method(activity, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?
            .l()?;
        let pkg = env.new_string(package)?;
        let intent = env
            .call_method(
                &pm,
                "getLaunchIntentForPackage",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::Object(&pkg)],
            )?
            .l()?;
        if intent.is_null() {
            return Ok(());
        }
        env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
        Ok(())
    })
}

// ---------- Play time ----------

/// True once the user granted usage access in Android's settings.
pub fn has_usage_access() -> bool {
    with_env(|env, activity| env.call_method(activity, "hasUsageAccess", "()Z", &[])?.z()).unwrap_or(false)
}

/// Opens Android's "Usage access" screen.
pub fn open_usage_access_settings() {
    if let Err(e) = with_env(|env, activity| env.call_method(activity, "openUsageAccessSettings", "()V", &[]).map(|_| ())) {
        log::error!("could not open usage access settings: {e}");
    }
}

/// Foreground time per package, see `crate::playtime::Report`. `Ok(None)`
/// without usage access. Call it off the UI thread.
pub fn play_time(packages: &[String]) -> Result<Option<crate::playtime::Report>, String> {
    let flat = with_env(|env, activity| {
        let array = env.new_object_array(packages.len() as i32, "java/lang/String", JObject::null())?;
        for (i, p) in packages.iter().enumerate() {
            let s = env.new_string(p)?;
            env.set_object_array_element(&array, i as i32, s)?;
        }
        let result = env
            .call_method(activity, "playTime", "([Ljava/lang/String;)[J", &[JValue::Object(&array)])?
            .l()?;
        if result.is_null() {
            return Ok(None);
        }
        let result = jni::objects::JLongArray::from(result);
        let len = env.get_array_length(&result)? as usize;
        let mut buf = vec![0i64; len];
        env.get_long_array_region(&result, 0, &mut buf)?;
        Ok(Some(buf))
    })?;
    flat.map(|v| crate::playtime::Report::parse(&v, packages.len())).transpose()
}
