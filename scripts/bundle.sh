#!/usr/bin/env bash
# Builds tune_journal.app for Apple Silicon and zips it for a GitHub release (design 10).
#
#   scripts/bundle.sh             build target/bundle/tune_journal.app and its zip
#   scripts/bundle.sh --version   print the version from Cargo.toml (the release tag must match)
#
# The app is signed ad hoc (no Apple Developer ID, so not notarized). The install script downloads it
# with curl, which marks nothing as quarantined, so Gatekeeper lets it open.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
if [[ "${1:-}" == "--version" ]]; then
  echo "$version"
  exit 0
fi

target=aarch64-apple-darwin
out=target/bundle
app="$out/tune_journal.app"
zip="$out/tune_journal-macos-arm64.zip"

cargo build --release --locked --target "$target"

rm -rf "$out"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$target/release/tune_journal" "$app/Contents/MacOS/"

# The icon: the image test renders tests/snapshots/app_icon.png at 1024 px.
iconset="$out/AppIcon.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" tests/snapshots/app_icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" tests/snapshots/app_icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$iconset"

cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>tune_journal</string>
  <key>CFBundleDisplayName</key><string>tune_journal</string>
  <key>CFBundleIdentifier</key><string>io.github.mihsamusev.tune-journal</string>
  <key>CFBundleExecutable</key><string>tune_journal</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null

codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

ditto -c -k --keepParent "$app" "$zip"
echo "$zip (tune_journal $version)"
