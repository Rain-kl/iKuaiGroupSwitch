#!/usr/bin/env bash
# Build the Android APK (signed release when all signing env vars are set, otherwise debug with release Rust lib).
set -euo pipefail
version_code="${1:-${GITHUB_RUN_NUMBER:-1}}"

root="$(cd "$(dirname "$0")/../.." && pwd)"
android_dir="$root/android"
dist="$root/dist"
version="$("$root/release/common/version.sh")"
output_apk="$dist/iKuaiGroupSwitch-${version}-android-arm64.apk"

cleanup() {
  rm -f "$android_dir/release.jks" "$android_dir/keystore.properties"
}
trap cleanup EXIT

mkdir -p "$dist"
cd "$android_dir"

if [[ -n "${ANDROID_KEYSTORE_BASE64:-}" && -n "${ANDROID_KEYSTORE_PASSWORD:-}" && -n "${ANDROID_KEY_ALIAS:-}" && -n "${ANDROID_KEY_PASSWORD:-}" ]]; then
  printf '%s' "$ANDROID_KEYSTORE_BASE64" | base64 --decode > "$android_dir/release.jks"
  cat > "$android_dir/keystore.properties" <<EOF
storeFile=release.jks
storePassword=${ANDROID_KEYSTORE_PASSWORD}
keyAlias=${ANDROID_KEY_ALIAS}
keyPassword=${ANDROID_KEY_PASSWORD}
EOF
  ./gradlew assembleRelease \
    -PappVersionName="$version" \
    -PappVersionCode="$version_code"
  cp "$android_dir/app/build/outputs/apk/release/app-release.apk" "$output_apk"
  variant="release (signed)"
else
  ./gradlew assembleDebug \
    -PappVersionName="$version" \
    -PappVersionCode="$version_code"
  cp "$android_dir/app/build/outputs/apk/debug/app-debug.apk" "$output_apk"
  variant="debug (Rust lib built with --release)"
fi

"$root/release/common/summary.sh" "Android (arm64-v8a)" "$version" "$output_apk" "$variant"
