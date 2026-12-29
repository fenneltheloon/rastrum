#!/usr/bin/env python3
"""Draws the editor's icon from the logo's (assets/logo/rastrum-icon.svg).

    python3 crates/rastrum-editor/packaging/icon.py

needs Pillow and resvg-py, and writes the files beside it: PNGs, icon.icns
(macOS), icon.ico (Windows) and icon-128.rgba (the window's icon).
"""
import io
from pathlib import Path

import resvg_py
from PIL import Image

here = Path(__file__).parent
svg = (here / "../../../assets/logo/rastrum-icon.svg").read_text()


def draw(n):
    png = resvg_py.svg_to_bytes(svg_string=svg, width=n, height=n)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA")


for n in (32, 128, 256, 512):
    draw(n).save(here / f"icon-{n}.png")
(here / "icon-128.rgba").write_bytes(draw(128).tobytes())
# Each size is drawn for itself, to be sharp.
sizes = [256, 128, 64, 48, 32, 24, 16]
draw(sizes[0]).save(here / "icon.ico", sizes=[(n, n) for n in sizes], append_images=[draw(n) for n in sizes[1:]])


def mac(n):
    """macOS leaves a margin of about a tenth around its icons."""
    inner = round(n * 824 / 1024 / 2) * 2
    icon = Image.new("RGBA", (n, n))
    icon.paste(draw(inner), ((n - inner) // 2,) * 2)
    return icon


sizes = [1024, 512, 256, 128, 64, 32]
mac(sizes[0]).save(here / "icon.icns", append_images=[mac(n) for n in sizes[1:]])
