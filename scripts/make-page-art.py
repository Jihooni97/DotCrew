"""Writes docs/art.js: the pixel characters and the project figures of the app, for the web page.
Run from the project folder after a change to src/pixels.rs or src/crew.rs."""
import json
import re

source = open("src/pixels.rs", encoding="utf-8").read()
pixels = []
for name, body in re.findall(r"Pixel::(\w+) => &Art \{(.*?)\n            \},", source, re.S):
    text = lambda key: re.search(rf'{key}: "([^"]*)"', body).group(1)
    tile = re.search(r"tile: \(0x(\w+), 0x(\w+)\)", body).groups()
    rows = re.search(r"rows: &\[(.*?)\]", body, re.S).group(1)
    pixels.append({
        "id": name.lower(), "ko": text("ko"), "en": text("en"), "cut": text("cut"),
        "tile": ["#" + c for c in tile],
        "colors": {k: "#" + c for k, c in re.findall(r"\('(.)', 0x(\w+)\)", body)},
        "rows": re.findall(r'"([^"]+)"', rows),
    })
assert len(pixels) == 12, len(pixels)

crew = open("src/crew.rs", encoding="utf-8").read()
parts = {}
for key in ("HEADS", "FACES", "FEET"):
    block = re.search(rf"const {key}:.*?= \[(.*?)\n\];", crew, re.S).group(1)
    parts[key.lower()] = [re.findall(r'"([^"]+)"', line) for line in block.strip().splitlines()]
colors = re.search(r"const COLORS:.*?= \[(.*?)\]", crew).group(1)
parts["colors"] = ["#" + c for c in re.findall(r"0x(\w+)", colors)]

with open("docs/art.js", "w", encoding="utf-8") as f:
    f.write("// Written by scripts/make-page-art.py.\n")
    f.write(f"const PIXELS = {json.dumps(pixels, ensure_ascii=False)};\n")
    f.write(f"const PARTS = {json.dumps(parts)};\n")
