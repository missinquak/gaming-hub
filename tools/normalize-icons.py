#!/usr/bin/env python3
"""Crop SVG Repo icons to their glyph, in place, so they fill the icon box.

SVG Repo icons sit in a 1024x1024 box with a lot of empty space around them,
which makes them look small at 24 px. This rewrites each file as a single
black path with a square viewBox around the glyph, where the glyph takes
`ratio` of the box. Running it again on a cropped file changes nothing.

Usage (needs ImageMagick `convert` and Pillow):
    python3 tools/normalize-icons.py 0.86 icons/ui/new-icon.svg      # UI icons
    python3 tools/normalize-icons.py 0.80 icons/avatars/new-icon.svg # avatars
"""
import io
import re
import subprocess
import sys

from PIL import Image

RENDER = 1024


def normalize(path, ratio):
    svg = open(path).read()
    d = re.search(r'<path[^>]*\sd="([^"]+)"', svg).group(1)
    vx, vy, vw, vh = map(float, re.search(r'viewBox="([^"]+)"', svg).group(1).replace(",", " ").split())
    png = subprocess.run(
        ["convert", "-background", "none", "-density", "300", path, "-resize", f"{RENDER}x{RENDER}", "png:-"],
        capture_output=True, check=True).stdout
    im = Image.open(io.BytesIO(png)).convert("RGBA")
    x0, y0, x1, y1 = im.getchannel("A").getbbox()
    sx, sy = vw / im.width, vh / im.height
    x0, x1 = vx + x0 * sx, vx + x1 * sx
    y0, y1 = vy + y0 * sy, vy + y1 * sy
    side = max(x1 - x0, y1 - y0) / ratio
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    box = f"{cx - side / 2:.1f} {cy - side / 2:.1f} {side:.1f} {side:.1f}"
    with open(path, "w") as f:
        f.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}"><path fill="#000000" d="{d}"/></svg>\n')


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    ratio = float(sys.argv[1])
    for p in sys.argv[2:]:
        normalize(p, ratio)
        print(p)
