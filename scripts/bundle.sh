#!/bin/bash
# Puts a built program into an app bundle and signs it. Used by install.sh and make-dmg.sh.
# Usage: scripts/bundle.sh <program> <path/DotCrew.app>
set -euo pipefail
cd "$(dirname "$0")/.."
BINARY="$1"
APP="$2"
BUNDLE_ID="com.dotcrew.app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/DotCrew"
cp assets/DotCrew.icns "$APP/Contents/Resources/"
# macOS plays a notification sound by name only from inside the app (names: SOUNDS in src/settings.rs).
cp assets/sounds/*.wav "$APP/Contents/Resources/"
cp LICENSE "$APP/Contents/Resources/"
# The licenses of the libraries, only needed when the app is given to other people.
[ -z "${EXTRA:-}" ] || cp "$EXTRA" "$APP/Contents/Resources/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>DotCrew</string>
<key>CFBundleDisplayName</key><string>DotCrew</string>
<key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
<key>CFBundleExecutable</key><string>DotCrew</string>
<key>CFBundleIconFile</key><string>DotCrew</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
<key>NSMicrophoneUsageDescription</key><string>So that you can speak your words in a chat instead of typing them. DotCrew listens only after you click the microphone.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>So that what you say in a chat becomes text.</string>
<key>NSAppleEventsUsageDescription</key><string>So that a click brings the terminal to the front in which an agent waits for you.</string>
</dict></plist>
PLIST
plutil -lint "$APP/Contents/Info.plist"
# Ad-hoc signature: macOS asks other people to allow the app once (see README.en.md). Only a paid Apple
# Developer ID and notarization would avoid that.
# The fixed requirement keeps the app "the same app" for macOS after an update. Without it an ad-hoc
# signature is known only by its hash, and permissions such as notifications can be lost each time.
codesign --force --sign - --identifier "$BUNDLE_ID" -r="designated => identifier \"$BUNDLE_ID\"" "$APP"
codesign --verify --strict "$APP"
