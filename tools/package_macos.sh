#!/usr/bin/env bash
set -euo pipefail

# Builds a standalone, double-clickable macOS application bundle:
#   dist/Audacity-RS.app
# and optionally packages dist/Audacity-RS.dmg when passed --dmg.
# Zero Python, Docker, or external runtime dependencies required!

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export PATH="$HOME/.cargo/bin:$PATH"
if [[ -d "/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk" ]]; then
  export SDKROOT="$(realpath /Library/Developer/CommandLineTools/SDKs/MacOSX.sdk)"
fi

echo "==> Building release binary (audacity-rs)..."
cargo build --release -p audacity-app --bin audacity-rs

APP_DIR="$ROOT/dist/Audacity-RS.app"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$ROOT/target/release/audacity-rs" "$APP_DIR/Contents/MacOS/Audacity-RS"
chmod +x "$APP_DIR/Contents/MacOS/Audacity-RS"

cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Audacity-RS</string>
  <key>CFBundleDisplayName</key>
  <string>Audacity-RS</string>
  <key>CFBundleIdentifier</key>
  <string>org.audacityteam.audacity-rs</string>
  <key>CFBundleVersion</key>
  <string>3.7.9</string>
  <key>CFBundleShortVersionString</key>
  <string>3.7.9</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleExecutable</key>
  <string>Audacity-RS</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>Audacity-RS needs access to your microphone to record audio.</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Audacity 3 Project</string>
      <key>CFBundleTypeRole</key>
      <string>Editor</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>aup3</string>
      </array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Audio File</string>
      <key>CFBundleTypeRole</key>
      <string>Editor</string>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>wav</string>
        <string>aiff</string>
        <string>flac</string>
        <string>mp3</string>
        <string>ogg</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
PLIST

echo "==> Built standalone app bundle: $APP_DIR"

if [[ "${1:-}" == "--dmg" ]]; then
  DMG_PATH="$ROOT/dist/Audacity-RS-3.7.9-macOS.dmg"
  rm -f "$DMG_PATH"
  hdiutil create -volname "Audacity-RS" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
  echo "==> Built DMG installer: $DMG_PATH"
fi
