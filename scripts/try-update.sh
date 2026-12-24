#!/bin/bash
# Lets a debug build of DotCrew update itself to a made-up version 9.0.0, in a folder of its own and without
# touching the installed app or its settings. Windows open for a moment. Takes less than a minute.
#   good      the new version runs in the place of the old one, also if macOS started the old one at login
#   changed   the file is not the one that was signed: the old version stays
#   crash     the new version ends at once: the old version comes back
#   hang      the new version never says that it runs: the old version comes back
set -euo pipefail
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || . "$HOME/.cargo/env"
WORK="$(mktemp -d)"
WORK="$(cd "$WORK" && pwd -P)"
ME="gui/$(id -u)"
CASES=(good changed crash hang)
finish() {
  for c in "${CASES[@]}"; do launchctl bootout "$ME/com.dotcrew.try-$c" 2>/dev/null || true; done
  pkill -f "$WORK/" || true
  sleep 1
  rm -rf "$WORK"
}
trap finish EXIT

# The same program with another number.
mkdir "$WORK/source"
git ls-files -co --exclude-standard | while read -r f; do [ ! -f "$f" ] || echo "$f"; done | tar -cf - -T - | tar -xf - -C "$WORK/source"
sed -i '' 's/^version = ".*"/version = "9.0.0"/' "$WORK/source/Cargo.toml"
cargo build --quiet --locked --bin dotcrew --example sign_update
(cd "$WORK/source" && CARGO_TARGET_DIR="$OLDPWD/target/try" cargo build --quiet --offline)
cat > "$WORK/bad.c" <<'C'
#include <stdio.h>
#include <string.h>
#include <unistd.h>
int main(int n, char **a) { if (n > 1 && !strcmp(a[1], "--version")) return puts("9.0.0") < 0; if (WAIT) sleep(600); return 3; }
C
cc -DWAIT=0 -o "$WORK/crash-program" "$WORK/bad.c"
cc -DWAIT=1 -o "$WORK/hang-program" "$WORK/bad.c"
SIGN=target/debug/examples/sign_update
KEY="$("$SIGN" new-key "$WORK/key")"
echo '{"version": "9.0.0", "mac": {"ko": ["시험"], "en": ["A try"]}}' > "$WORK/notes.json"

bundle() { # program, app, id
  scripts/bundle.sh "$1" "$2" > /dev/null 2>&1
  /usr/libexec/PlistBuddy -c "Set CFBundleIdentifier $3" "$2/Contents/Info.plist"
  codesign --force --sign - "$2" 2> /dev/null
}

for c in "${CASES[@]}"; do
  D="$WORK/$c"
  mkdir -p "$D/apps" "$D/web" "$D/disk" "$D/home/Library/Application Support/DotCrew"
  case $c in good|changed) NEW=target/try/debug/dotcrew ;; *) NEW="$WORK/$c-program" ;; esac
  bundle target/debug/dotcrew "$D/apps/DotCrew.app" "com.dotcrew.try-$c"
  bundle "$NEW" "$D/disk/DotCrew.app" "com.dotcrew.try-$c"
  hdiutil create -quiet -volname DotCrew -srcfolder "$D/disk" -fs HFS+ -format UDZO "$D/web/DotCrew-9.0.0-mac.dmg"
  DOTCREW_UPDATE_KEY="$KEY" "$SIGN" "$WORK/key" mac 9.0.0 "$D/web/DotCrew-9.0.0-mac.dmg" "$WORK/notes.json" "$D/web/DotCrew-9.0.0-mac.update" > /dev/null
  [ $c != changed ] || printf 'X' | dd of="$D/web/DotCrew-9.0.0-mac.dmg" bs=1 seek=2000 conv=notrunc 2> /dev/null
  echo '[{"tag_name": "v9.0.0", "prerelease": false, "draft": false, "assets": [{"name": "DotCrew-9.0.0-mac.dmg"}, {"name": "DotCrew-9.0.0-mac.update"}]}]' > "$D/web/releases.json"
  # Announced already, so that no notification appears.
  echo '{"update_told": "9.0.0"}' > "$D/home/Library/Application Support/DotCrew/store.json"
  echo '{"claude_limits": false, "language": "Ko"}' > "$D/home/Library/Application Support/DotCrew/settings.json"
  cat > "$D/job.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.dotcrew.try-$c</string>
<key>ProgramArguments</key><array><string>$D/apps/DotCrew.app/Contents/MacOS/DotCrew</string></array>
<key>EnvironmentVariables</key><dict>
<key>HOME</key><string>$D/home</string>
<key>DOTCREW_UPDATES</key><string>file://$D/web</string>
<key>DOTCREW_UPDATE_KEY</key><string>$KEY</string>
</dict>
<key>StandardErrorPath</key><string>$D/log</string>
<key>RunAtLoad</key><true/>
</dict></plist>
PLIST
  launchctl bootstrap "$ME" "$D/job.plist"
done

running() { pgrep -f "^$WORK/$1/apps/DotCrew.app/Contents/MacOS/DotCrew" || true; }
number() { plutil -extract CFBundleShortVersionString raw "$WORK/$1/apps/DotCrew.app/Contents/Info.plist" 2> /dev/null; }
OWN="$(target/debug/dotcrew --version)"
FAILED=0
check() { if [ "$2" = "$3" ]; then echo "ok: $1"; else echo "NOT OK: $1: $2 and not $3"; FAILED=1; fi }
said() { grep -c "$2" "$WORK/$1/log" || true; }

for _ in $(seq 1 200); do
  [ "$(said changed Signature)" -gt 0 ] && [ "$(said crash Start)" -gt 0 ] && [ "$(said hang Start)" -gt 0 ] && [ ! -e "$WORK/good/home/Library/Application Support/DotCrew/update" ] && pgrep -f "^$WORK/good/.*--updated" > /dev/null && break
  sleep 0.5
done
sleep 2
check "good: the new version runs" "$(ps -o args= -p "$(running good | head -1)" 2> /dev/null | sed 's/.* //')" "--updated"
check "good: and nothing else" "$(running good | wc -l | tr -d ' ')" 1
for c in changed crash hang; do
  check "$c: the old version still runs" "$(running $c | wc -l | tr -d ' ')" 1
  check "$c: and has its place" "$("$WORK/$c/apps/DotCrew.app/Contents/MacOS/DotCrew" --version)" "$OWN"
done
check "good: in the right place" "$("$WORK/good/apps/DotCrew.app/Contents/MacOS/DotCrew" --version)" 9.0.0
for c in "${CASES[@]}"; do
  check "$c: nothing is left over" "$(ls -A "$WORK/$c/apps" | tr '\n' ' ')" "DotCrew.app "
  check "$c: the download is gone" "$([ -e "$WORK/$c/home/Library/Application Support/DotCrew/update" ] && echo there || echo gone)" gone
  check "$c: no disk is left" "$(mount | grep -c "$WORK/$c/" || true)" 0
  [ ! -s "$WORK/$c/log" ] || sed "s|$WORK|...|g; s/^/   $c: /" "$WORK/$c/log" | sort | uniq -c | head -8
done
exit $FAILED
