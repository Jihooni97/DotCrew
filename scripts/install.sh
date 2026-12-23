#!/bin/bash
# Builds DotCrew.app and installs it. Run again after a code change to update the installed app.
# Usage: scripts/install.sh [target folder, default /Applications]
set -euo pipefail
cd "$(dirname "$0")/.."
DEST="${1:-/Applications}"
BUNDLE_ID="com.dotcrew.app"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
command -v cargo >/dev/null || . "$HOME/.cargo/env"

cargo build --release

APP="target/bundle/DotCrew.app"
scripts/bundle.sh target/release/dotcrew "$APP"

TARGET="$DEST/DotCrew.app"
if [ -e "$TARGET" ]; then
  FOUND="$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$TARGET/Contents/Info.plist" 2>/dev/null || true)"
  if [ "$FOUND" != "$BUNDLE_ID" ]; then
    echo "$TARGET is a different app ($FOUND). Nothing was replaced." >&2
    exit 1
  fi
  rm -rf "$TARGET"
fi
ditto "$APP" "$TARGET"
echo "Installed $TARGET ($VERSION)"
