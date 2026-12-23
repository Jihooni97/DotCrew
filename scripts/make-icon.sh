#!/bin/bash
# Draws assets/DotCrew.icns from the default pixel character (src/pixels.rs).
# Run after a change to that character, then run scripts/install.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || . "$HOME/.cargo/env"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
cargo run --release --quiet -- --export-icon "$WORK/icon.png"
mkdir "$WORK/app.iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size "$WORK/icon.png" --out "$WORK/app.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$WORK/icon.png" --out "$WORK/app.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$WORK/app.iconset" -o assets/DotCrew.icns
echo "Wrote assets/DotCrew.icns"
