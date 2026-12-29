#!/usr/bin/env bash
# Build, ad-hoc sign, and archive the macOS app bundle using the commit-hash version.
set -euo pipefail
target="${1:-aarch64-apple-darwin}"
version_code="${2:-${GITHUB_RUN_NUMBER:-1}}"

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

case "$target" in
  aarch64-apple-darwin) arch=arm64 ;;
  x86_64-apple-darwin) arch=x64 ;;
  *) echo "unsupported macOS target: $target" >&2; exit 1 ;;
esac

version="$("$root/release/common/version.sh")"
binary="$root/target/$target/release/ikuai-group-switch"
dist="$root/dist"
app_dir="$dist/iKuaiGroupSwitch.app"
archive="$dist/iKuaiGroupSwitch-${version}-macos-${arch}.zip"

cargo build --release --locked --target "$target" --bin ikuai-group-switch

rm -rf "$app_dir" "$archive"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
cp "$binary" "$app_dir/Contents/MacOS/ikuai-group-switch"
chmod +x "$app_dir/Contents/MacOS/ikuai-group-switch"
cp "$root/assets/macos/AppIcon.icns" "$app_dir/Contents/Resources/AppIcon.icns"

cat > "$app_dir/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>iKuai 分组开关</string>
  <key>CFBundleDisplayName</key>
  <string>iKuai 分组开关</string>
  <key>CFBundleIdentifier</key>
  <string>com.ikuai.groupswitch</string>
  <key>CFBundleExecutable</key>
  <string>ikuai-group-switch</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>CFBundleVersion</key>
  <string>${version_code}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

codesign --force --deep --sign - "$app_dir"
ditto -c -k --sequesterRsrc --keepParent "$app_dir" "$archive"

"$root/release/common/summary.sh" "macOS (${arch})" "$version" "$archive"
