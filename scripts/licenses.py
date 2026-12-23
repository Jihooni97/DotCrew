"""Prints the licenses of all libraries in DotCrew. Reads `cargo metadata` from standard input."""
import json
import os
import sys

NAMES = ("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE", "OFL", "UFL")

texts = {}
plain = []
for p in sorted(json.load(sys.stdin)["packages"], key=lambda p: (p["name"], p["version"])):
    if p["source"] is None:
        continue
    name = f'{p["name"]} {p["version"]}'
    folder = os.path.dirname(p["manifest_path"])
    found = [os.path.join(folder, f) for f in sorted(os.listdir(folder)) if f.upper().startswith(NAMES)]
    fonts = os.path.join(folder, "fonts")
    if os.path.isdir(fonts):
        found += [os.path.join(fonts, f) for f in sorted(os.listdir(fonts)) if f.endswith(".txt")]
    for path in filter(os.path.isfile, found):
        with open(path, encoding="utf-8", errors="replace") as f:
            texts.setdefault(f.read().strip(), []).append(f"{name} ({os.path.basename(path)})")
    by = ", ".join(a.split(" <")[0] for a in p["authors"]) or "its contributors"
    plain.append(f'{name}: {p["license"]}, by {by}, {p["repository"] or "crates.io"}')

print("DotCrew uses these libraries:\n\n" + "\n".join(plain))
for text, users in texts.items():
    print("\n" + "=" * 80 + "\n" + "\n".join(users) + "\n" + "-" * 80 + "\n" + text)
