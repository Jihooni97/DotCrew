#!/bin/bash
# Makes the moving pictures of README.md and the web page, in both languages: docs/images/demo-<ko|en>.webp for the
# Mac and demo-win-<ko|en>.webp for Windows, and a still one beside each for people who do not want motion.
#   scripts/make-demo.sh [mac|win]     only one of the two systems
# The scene is scripts/demo/index.html; the cards in
# it are drawn by the app. Needs Google Chrome, and cwebp and img2webp (brew install webp).
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || . "$HOME/.cargo/env"
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
RATE=30 SECONDS_LONG=10 SHEET=10 SCALE=1.5 WIDE=1440 HIGH=810
FRAMES=$((RATE * SECONDS_LONG))
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
cargo build --quiet --locked

sheet() { # <language> <first frame> <system>
  local out="$WORK/$3-$1-sheet-$2.png"
  # Chrome does not always end by itself once the picture is there.
  "$CHROME" --headless=new --disable-gpu --allow-file-access-from-files --user-data-dir="$WORK/chrome-$3-$1-$2" \
    --force-device-scale-factor=$SCALE --window-size=960,$((540 * SHEET)) --virtual-time-budget=3000 --screenshot="$out" \
    "file://$PWD/scripts/demo/index.html?system=$3&lang=$1&from=$2&count=$SHEET&rate=$RATE&cards=$WORK" >/dev/null 2>&1 &
  local pid=$!
  for _ in $(seq 80); do [ -s "$out" ] && break; sleep .5; done
  sleep 1
  kill $pid 2>/dev/null || true
  [ -s "$out" ] || { echo "no picture from Chrome: $3 $1 $2" >&2; return 1; }
  for ((i = 0; i < SHEET; i++)); do
    cwebp -quiet -lossless -z 1 -crop 0 $((i * HIGH)) $WIDE $HIGH "$out" -o "$(printf '%s/%s-%s-%03d.webp' "$WORK" "$3" "$1" $(($2 + i)))"
  done
}

for L in ko en; do
  HOME_OF="$WORK/home-$L"
  mkdir -p "$HOME_OF/Library/Application Support/DotCrew"
  [ $L = ko ] && NAME=Ko || NAME=En
  echo "{\"language\":\"$NAME\"}" > "$HOME_OF/Library/Application Support/DotCrew/settings.json"
  for N in 2 3; do
    HOME="$HOME_OF" DOTCREW_DEMO=story$N target/debug/dotcrew --screenshot-card "$WORK/story-$L-$N.png"
    # The card of Windows, at two pixels per point.
    HOME="$HOME_OF" DOTCREW_DEMO=story$N target/debug/dotcrew --screenshot-board "$WORK/story-win-$L-$N.png" 2
  done
  for SYSTEM in ${1:-mac win}; do
    # Three at a time.
    for ((F = 0; F < FRAMES; F += SHEET * 3)); do
      PIDS=()
      for K in 0 1 2; do [ $((F + K * SHEET)) -lt $FRAMES ] && { sheet $L $((F + K * SHEET)) $SYSTEM & PIDS+=($!); }; done
      for P in "${PIDS[@]}"; do wait "$P"; done
    done
    [ $SYSTEM = win ] && NAME="win-$L" || NAME="$L"
    img2webp -loop 0 -lossy -q 90 -m 4 -d $((1000 / RATE)) "$WORK/$SYSTEM-$L"-[0-9][0-9][0-9].webp -o "docs/images/demo-$NAME.webp" >/dev/null
    # The card with the question, at 5.5 seconds.
    dwebp -quiet "$WORK/$SYSTEM-$L-$(printf '%03d' $((RATE * 11 / 2))).webp" -o "$WORK/still.png"
    cwebp -quiet -q 82 "$WORK/still.png" -o "docs/images/demo-$NAME-still.webp"
  done
done
ls -la docs/images/demo-*
