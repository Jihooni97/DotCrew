#!/bin/bash
# Builds target/dmg/DotCrew-<version>-<processor>.dmg, the file for other people to download.
# With both Rust targets installed (rustup target add x86_64-apple-darwin) it runs on every Mac,
# otherwise only on the processor type of this one.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || . "$HOME/.cargo/env"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
OUT="target/dmg"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# Rust writes the paths of the source files into the program. They contain the name of the person who
# builds it, so they are shortened. A folder of its own keeps the everyday build from starting over.
export CARGO_TARGET_DIR="$PWD/target/public"
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTFLAGS="--remap-path-prefix=$HOME=/home --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/dotcrew -C strip=symbols"

BINARIES=()
NAMES=()
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  [ -d "$(rustc --print sysroot)/lib/rustlib/$target/lib" ] || continue
  cargo build --release --locked --target "$target"
  BINARIES+=("$CARGO_TARGET_DIR/$target/release/dotcrew")
  NAMES+=("$target")
done
[ ${#BINARIES[@]} -gt 0 ] || { echo "No Rust target for macOS is installed." >&2; exit 1; }
case "${NAMES[*]}" in
  *" "*) KIND="universal" ;;
  aarch64*) KIND="apple-silicon" ;;
  *) KIND="intel" ;;
esac
lipo -create "${BINARIES[@]}" -output "$WORK/dotcrew"
if grep -qaF "$HOME" "$WORK/dotcrew"; then
  echo "The program contains the path $HOME. Nothing was packed." >&2
  exit 1
fi

mkdir "$WORK/disk"
APP="$WORK/disk/DotCrew.app"
cargo metadata --locked --format-version 1 --filter-platform "${NAMES[0]}" | python3 -I scripts/licenses.py > "$WORK/LICENSES.txt"
EXTRA="$WORK/LICENSES.txt" scripts/bundle.sh "$WORK/dotcrew" "$APP"
ln -s /Applications "$WORK/disk/Applications"

mkdir -p "$OUT"
DMG="$OUT/DotCrew-$VERSION-$KIND.dmg"
rm -f "$DMG" "$DMG.sha256"
hdiutil create -quiet -volname DotCrew -srcfolder "$WORK/disk" -fs HFS+ -format UDZO "$DMG"
hdiutil verify -quiet "$DMG"
(cd "$OUT" && shasum -a 256 "$(basename "$DMG")" | tee "$(basename "$DMG").sha256")
echo "Wrote $DMG"
grep -q "v$VERSION/$(basename "$DMG")" docs/index.html || echo "The download links in docs/index.html still point to another version."
grep -q "id=\"v$VERSION\"" docs/updates.html || echo "docs/updates.html does not tell what is new in $VERSION."
