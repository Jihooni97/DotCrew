#!/bin/bash
# Writes the signed note that lets DotCrew install a new version by itself (see "New versions" in RULES.md).
# Publish it in the same release as the file, under the name it gets here.
# Usage: scripts/sign-update.sh <mac|windows> <DotCrew-....dmg or .zip>
# The key is ../keys/update.key, or DOTCREW_KEY. What is new comes from scripts/notes.json.
set -euo pipefail
SYSTEM="$1"
FILE="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || . "$HOME/.cargo/env"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cargo run --quiet --locked --example sign_update -- "${DOTCREW_KEY:-../keys/update.key}" "$SYSTEM" "$VERSION" "$FILE" scripts/notes.json "$(dirname "$FILE")/DotCrew-$VERSION-$SYSTEM.update"
