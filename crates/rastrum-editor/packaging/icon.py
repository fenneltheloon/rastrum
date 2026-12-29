#!/usr/bin/env python3
"""Draws the editor's icon: a treble clef on the five lines a rastrum draws.

    python3 crates/rastrum-editor/packaging/icon.py

needs Pillow, and writes the files beside it: PNGs, icon.icns (macOS),
icon.ico (Windows) and icon-128.rgba (the window's icon).
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

here = Path(__file__).parent
S = 1024
img = Image.new("RGBA", (S * 2, S * 2))
d = ImageDraw.Draw(img)
s = 2
# macOS leaves a margin of about a tenth around its icons.
edge = 88
d.rounded_rectangle([edge * s, edge * s, (S - edge) * s, (S - edge) * s], 190 * s, fill=(30, 58, 110, 255))
space = 108
middle = 512
for i in range(-2, 3):
    y = (middle + i * space) * s
    d.rectangle([edge * s, y - 6 * s, (S - edge) * s, y + 6 * s], fill=(150, 178, 224, 255))
# A SMuFL em is four staff spaces; the clef's origin is the G line.
font = ImageFont.truetype(str(here / "../../../assets/bravura/Bravura.otf"), space * 4 * s)
glyph = "\ue050"
left, _, right, _ = d.textbbox((0, 0), glyph, font=font, anchor="ls")
d.text(((512 * s) - (left + right) / 2, (middle + space) * s), glyph, font=font, anchor="ls", fill=(255, 255, 255, 255))
full = img.resize((S, S), Image.LANCZOS)
for n in (32, 128, 256, 512):
    full.resize((n, n), Image.LANCZOS).save(here / f"icon-{n}.png")
(here / "icon-128.rgba").write_bytes(full.resize((128, 128), Image.LANCZOS).tobytes())
full.save(here / "icon.icns")
full.save(here / "icon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
