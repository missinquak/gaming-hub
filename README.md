# gaming-hub
An alternative version of Samsung's Gaming Hub: a minimal game launcher for
Android, written in Rust with [Slint](https://slint.dev). No accounts, no
streaks, no online games.

## Building

### Prerequisites

1. **Rust** (1.85 or newer). Install via [rustup](https://rustup.rs). Then the Android target:
```sh
rustup target add aarch64-linux-android
```
(Add `armv7-linux-androideabi` / `x86_64-linux-android` too if you want older phones or the emulator, and list them in `build_targets` in `Cargo.toml`.)

2. **Android SDK** with: 
- an SDK platform (e.g. `platforms;android-35`) 
- build tools 35 or newer (`build-tools;35.0.0`). Slint compiles a small Java helper with `javac` + `d8` during the build, so these are needed even though the app itself is all Rust. 
- **Android NDK** (`ndk;27.x` or similar)

The easiest route is Android Studio's SDK Manager, or `sdkmanager` from the command-line tools.

> [!TIP] 
> ## Arch linux install
> AUR package: `android-sdk-cmdline-tools-latest` (puts the SDK in `/opt/android-sdk`), then:
> ```sh
> sudo /opt/android-sdk/cmdline-tools/latest/bin/sdkmanager --licenses
> ```
> ```sh
> sudo /opt/android-sdk/cmdline-tools/latest/bin/sdkmanager "platform-tools" "platforms;android-35" "build-tools;35.0.0" "ndk;27.2.12479018"
> ```
> Run `sdkmanager --list` to see the newest NDK version.

3. **JDK 17** (JDK 21+ can break `d8` with older build tools; build tools 35 is fine).

4. Environment variables. Point `ANDROID_HOME` at your SDK

> [!NOTE] 
> ## bash / zsh (`~/.bashrc` or `~/.zshrc`):
> ```sh
> export ANDROID_HOME=/opt/android-sdk && \
> export ANDROID_NDK_ROOT=$ANDROID_HOME/ndk/<version> && \
> export JAVA_HOME=/usr/lib/jvm/java-17-openjdk  && \
> export PATH=$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH
> ```

> [!NOTE] 
> ## fish (`~/.config/fish/config.fish`):
> ```fish
> set -gx ANDROID_HOME /opt/android-sdk && \
> set -gx ANDROID_NDK_ROOT $ANDROID_HOME/ndk/<version> && \
> set -gx JAVA_HOME /usr/lib/jvm/java-17-openjdk && \
> fish_add_path $ANDROID_HOME/cmdline-tools/latest/bin $ANDROID_HOME/platform-tools
> ```
> Replace `<version>` with the folder name inside `$ANDROID_HOME/ndk/`.
> `platform-tools` gives you `adb`, which the run command uses to install on the phone.

5. A packaging tool: [cargo-apk2](https://crates.io/crates/cargo-apk2).
Install with `cargo install cargo-apk2`

### Build and run on a phone

Connect your phone to PC with USB cable, enable USB debugging in phone settings and allow USB debugging with your PC.

Check if your phone is connected:

```sh
adb devices
```

Debug build:
```sh
cargo apk2 run --target aarch64-linux-android --lib
```

Release build:
```sh
cargo apk2 build --target aarch64-linux-android --lib --release
```


### Release APK (install without adb)

```sh
./build-apk.sh
```

Builds a signed release APK named `gaming-hub-v<version>.apk` (the version comes
from `Cargo.toml`) in the project folder. Copy it to a phone and open it to
install; Android asks once to allow installing from that app.

The first run creates the signing key, `release.keystore` plus its password in
`release.keystore.pass`. **Back both up.** Android only installs an update
signed with the same key, so without them users have to uninstall (and lose
their profile) to update. The key, its password, the APKs and the script itself
are in `.gitignore`.

An APK built with `cargo apk2 run` is signed with the debug key, so to switch a
phone from a debug build to a release build, uninstall the app first (once).

### Run on the desktop (for quick UI work)

```sh
cargo run
```

Opens the UI in a phone-sized window. Settings and profile go to
`~/.local/share/gaming-hub/` (Linux). There's no system photo picker on the
desktop, so "Choose from gallery" takes the newest image in `~/Pictures`.
Press `Esc` for Android's back button.

<details>
  <summary>## Technical info</summary>

The APK settings (package name, label, min SDK 29 / Android 10, permissions)
live in `[package.metadata.android]` in `Cargo.toml`. Change the package name
`dev.deltashrimp.gaminghub` to whatever you want before publishing.
The launcher icon (an adaptive icon from the Figma design) is in `android/res/`.

### Project layout

```
ui/                    Slint UI
  app.slint            window, pager, navigation bar, dialogs, back handling
  state.slint          AppState: data shared with Rust
  theme/theme.slint    MD3 tokens: colours, type scale, shapes, motion
  theme/icons.slint    every icon used by the app
  components/          MD3 components (buttons, switch, segmented button, text field, cards, dialog...)
  pages/               profile, main (games), settings
  sheets/              profile editor, crop screen, theme picker
src/
  lib.rs               android_main entry point
  main.rs              desktop entry point
  app.rs               wires the UI to settings, profile, photo picker and games
  settings.rs          settings model + settings.json
  profile.rs           profile model, profile.json, avatar.png
  games.rs             game library (detection plugs in here next)
  i18n.rs              language selection
  themes/              colour themes (built-in + generated collection.rs)
  platform/            Android (JNI) and desktop implementations
translations/          gettext .po files (bundled into the binary)
tools/
  mui_themes.py        converts mui-theme-collection to MD3 roles
  normalize-icons.py   crops SVG Repo icons to their glyph
icons/                 SVG icons: ui/ and avatars/ (see icons/README.md)
android/java/          MainActivity: NativeActivity + photo picker + game detection
android/res/           launcher icon
```

### Photo picker

Slint runs inside Android's `NativeActivity`, which can't receive results from
other activities. `android/java/dev/deltashrimp/gaminghub/MainActivity.java` is a tiny
subclass that opens the system photo picker (Android 13+, or the file picker on
10-12), decodes the chosen image and hands it to Rust. No storage permission is
needed. The photo then goes through the crop screen and only the 512 px crop is
stored in app-private storage.

If you change the package name, move the Java file to the matching folder and
update its `package` line and the activity `name` in `Cargo.toml`.

### Motion

Animation style maps to MD3 motion schemes in `ui/theme/theme.slint`:

| Style | Spatial (movement, size) | Effects (colour, fade) |
|---|---|---|
| Expressive | spring, bounce 0.25, 350/500/650 ms | 150/200/300 ms |
| Normal | spring, bounce 0.08, 300/400/550 ms | 150/200/300 ms |
| Calm | emphasized decelerate, no overshoot, 400/550/700 ms | 250/300/400 ms |

Animations off sets every duration to 0.

### Navigation bar size

Settings → Appearance has a slider that sizes the navigation bar from 80% to
150% in steps of 10% (default 100%, stored as `navbar_scale` in
`settings.json`). Every size in `ui/components/navbar.slint` follows
`AppState.navbar-scale`, and pages leave `AppState.navbar-space` free at the
bottom so the last items stay above a bigger bar.

### Themes

Every colour comes from the MD3 roles in `ColorRoles` (`ui/theme/theme.slint`).
`src/themes/` holds the themes: the built-in pair in `mod.rs` and the
converted collection in `collection.rs`, which is generated. MUI themes only
define primary, secondary, error, background, text and divider colours, so
`tools/mui_themes.py` derives the remaining roles (surface containers,
outlines, on-colours) and checks WCAG contrast so text stays readable. The
theme's main primary colour becomes `primary-container`, the vivid accent this
app uses for filled buttons, switches and the active navigation item.

To regenerate after a new release of the collection:

```sh
curl -sLO https://registry.npmjs.org/mui-theme-collection/-/mui-theme-collection-1.0.3.tgz
mkdir pkg && tar xzf mui-theme-collection-1.0.3.tgz -C pkg
python3 -I tools/mui_themes.py pkg/package/src/themes > src/themes/collection.rs
```

The Slint style is `material`, not `material-dark`: the dark variant would pin
`Palette.color-scheme` to dark, and the app reads it to follow the system.
Slint picks dark or light status bar icons from the window background by itself.

### Translations

Strings are marked with `@tr(...)` in `.slint` files. After changing UI text:

```sh
cargo install slint-tr-extractor
find ui -name '*.slint' | xargs slint-tr-extractor --no-default-translation-context -o translations/gaming-hub.pot
msgmerge -U translations/ru/LC_MESSAGES/gaming-hub.po translations/gaming-hub.pot
msgmerge -U translations/cs/LC_MESSAGES/gaming-hub.po translations/gaming-hub.pot
```

Then fill in the new strings. A new language is a new folder
`translations/<code>/LC_MESSAGES/gaming-hub.po` plus an entry in
`settings.rs`, `i18n.rs` and the language list in `ui/pages/settings.slint`.

</details>

## Licences

- App code: Apache-2.0 (see `LICENSE`).
- Slint is used under its royalty-free licence, which asks for the "Made with
  Slint" badge in the About dialog (already there).
- Icons: see `icons/README.md`.
- Colour themes in `src/themes/collection.rs`: converted from
  [mui-theme-collection](https://github.com/zenzjtech/mui-theme-collection), MIT.
