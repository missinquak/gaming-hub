#!/usr/bin/env bash
# Builds a signed release APK, gaming-hub-v<version>.apk, that can be installed
# straight on a phone (open the file, allow "install unknown apps"). No adb.
#
#   ./build-apk.sh          (works from fish too)
#
# The first run creates a signing key: release.keystore + release.keystore.pass.
# Back both up somewhere safe. Android only installs an update if it is signed
# with the same key, so losing them means users must uninstall to update.
# Both files are in .gitignore; never commit them.
set -euo pipefail
cd "$(dirname "$0")"

KEYSTORE=release.keystore
PASS_FILE=release.keystore.pass
ALIAS=gaming-hub
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-/opt/android-sdk}}"

die() { echo "error: $*" >&2; exit 1; }

VERSION=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n1)
[ -n "$VERSION" ] || die "could not read the version from Cargo.toml"
OUT="gaming-hub-v$VERSION.apk"

BUILD_TOOLS=$(ls -d "$SDK"/build-tools/*/ 2>/dev/null | sort -V | tail -n1)
APKSIGNER="${BUILD_TOOLS}apksigner"
[ -x "$APKSIGNER" ] || die "apksigner not found in $SDK/build-tools (set ANDROID_HOME)"
command -v keytool >/dev/null || die "keytool not found (install a JDK)"
command -v cargo >/dev/null || die "cargo not found"

# ---- Signing key (created once) ----
if [ ! -f "$KEYSTORE" ]; then
    echo "==> Creating signing key $KEYSTORE (back it up together with $PASS_FILE)"
    umask 077
    head -c 32 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 32 > "$PASS_FILE"
    keytool -genkeypair -noprompt -v \
        -keystore "$KEYSTORE" -storetype PKCS12 \
        -storepass:file "$PASS_FILE" -keypass:file "$PASS_FILE" \
        -alias "$ALIAS" -keyalg RSA -keysize 4096 -validity 10000 \
        -dname "CN=Gaming Hub" >/dev/null
fi
[ -f "$PASS_FILE" ] || die "$KEYSTORE exists but $PASS_FILE is missing"

# ---- Build ----
echo "==> Building release v$VERSION"
# cargo-apk2 refuses a release build without a keystore; give it ours.
CARGO_APK_RELEASE_KEYSTORE="$PWD/$KEYSTORE" \
CARGO_APK_RELEASE_KEYSTORE_PASSWORD="$(cat "$PASS_FILE")" \
    cargo apk2 build --release --lib

BUILT=$(ls -t target/release/apk/*.apk 2>/dev/null | head -n1)
[ -n "$BUILT" ] || die "no APK found in target/release/apk/"

# ---- Sign with the release key (replaces cargo-apk2's own signature) ----
echo "==> Signing $OUT"
"$APKSIGNER" sign --ks "$KEYSTORE" --ks-key-alias "$ALIAS" \
    --ks-pass "file:$PASS_FILE" \
    --out "$OUT" "$BUILT"
rm -f "$OUT.idsig"
"$APKSIGNER" verify "$OUT"

echo "==> Done: $OUT ($(du -h "$OUT" | cut -f1))"
