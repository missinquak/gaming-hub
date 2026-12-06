#!/usr/bin/env python3
"""Converts the themes of the npm package `mui-theme-collection` (MIT,
https://github.com/zenzjtech/mui-theme-collection) into MD3 colour roles and
writes them to src/themes/collection.rs.

Usage:
    curl -sLO https://registry.npmjs.org/mui-theme-collection/-/mui-theme-collection-1.0.3.tgz
    mkdir pkg && tar xzf mui-theme-collection-1.0.3.tgz -C pkg
    python3 -I tools/mui_themes.py pkg/package/src/themes > src/themes/collection.rs

MUI themes only define a few colours (primary, secondary, error, background,
text, divider), so the rest of the MD3 roles are derived from them, checking
WCAG contrast so text stays readable. This app uses `primary-container` as its
vivid accent (filled buttons, switches, the active navigation item), so the
theme's main primary colour goes there and `primary` gets a variant that
reads well as text on the background.
"""
import json
import os
import re
import sys


def parse_color(s, bg=None):
    s = s.strip()
    if s.startswith("#"):
        h = s[1:]
        if len(h) == 3:
            h = "".join(c * 2 for c in h)
        return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))
    m = re.match(r"rgba?\(([^)]*)\)", s)
    if m:
        parts = [float(p) for p in m.group(1).split(",")]
        rgb = tuple(parts[:3])
        a = parts[3] if len(parts) > 3 else 1.0
        if bg is None:
            bg = (0, 0, 0)
        return tuple(round(rgb[i] * a + bg[i] * (1 - a)) for i in range(3))
    raise ValueError(s)


def lum(c):
    def ch(v):
        v /= 255
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = (ch(v) for v in c)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def mix(a, b, t):
    """t of a, 1 - t of b."""
    return tuple(round(a[i] * t + b[i] * (1 - t)) for i in range(3))


def push(c, against, toward, target):
    """Moves `c` toward `toward` until it reaches `target` contrast with `against`."""
    t = 0.0
    out = c
    while contrast(out, against) < target and t < 1.0:
        t += 0.05
        out = mix(toward, c, t)
    return out


def best(candidates, against, target):
    for c in candidates:
        if contrast(c, against) >= target:
            return c
    return max(candidates, key=lambda c: contrast(c, against))


BLACK, WHITE = (0, 0, 0), (255, 255, 255)


def block(src, key):
    m = re.search(r"\b" + key + r":\s*\{([^}]*)\}", src)
    return m.group(1) if m else ""


def field(blk, key):
    m = re.search(r"\b" + key + r":\s*'([^']+)'", blk)
    return m.group(1) if m else None


def convert(path):
    src = open(path, encoding="utf-8").read()
    name = re.search(r"name:\s*['\"](.+?)['\"],", src).group(1).replace("\\'", "'")
    tid = re.search(r"\bid:\s*'([^']+)'", src).group(1)
    pal = src[src.index("palette:"):]
    dark = re.search(r"mode:\s*'(\w+)'", pal).group(1) == "dark"

    bgb = block(pal, "background")
    bg = parse_color(field(bgb, "default"))
    txt = block(pal, "text")
    fg = parse_color(field(txt, "primary"), bg)
    fg2 = parse_color(field(txt, "secondary"), bg)
    pri = block(pal, "primary")
    sec = block(pal, "secondary")
    err = block(pal, "error")
    p_main = parse_color(field(pri, "main"))
    p_light = parse_color(field(pri, "light") or field(pri, "main"))
    p_dark = parse_color(field(pri, "dark") or field(pri, "main"))
    p_contrast = parse_color(field(pri, "contrastText") or "#ffffff")
    s_main = parse_color(field(sec, "main"))
    e_main = parse_color(field(err, "main"))

    extreme = WHITE if dark else BLACK
    far = BLACK if dark else WHITE

    surface = bg
    if dark:
        lowest = mix(BLACK, bg, 0.35)
    else:
        lowest = mix(WHITE, bg, 0.6)
    low = mix(fg, bg, 0.035)
    cont = mix(fg, bg, 0.065)
    high = mix(fg, bg, 0.10)
    highest = mix(fg, bg, 0.14)

    on_surface = push(fg, highest, extreme, 7.0)
    on_surface_variant = push(fg2, high, on_surface, 4.5)

    # Vivid accent: the theme's own primary colour.
    primary_container = p_main
    on_primary_container = best([p_contrast, bg, fg, far, extreme], primary_container, 4.5)
    # Accent for text and icons on surfaces.
    primary = push(p_light if dark else p_dark, cont, extreme, 4.5)
    on_primary = best([bg, far, extreme], primary, 4.5)

    secondary_container = mix(s_main, surface, 0.35 if dark else 0.28)
    on_secondary_container = push(mix(s_main, on_surface, 0.25), secondary_container, extreme, 7.0)

    outline = push(mix(fg, bg, 0.45), surface, extreme, 3.0)
    outline_variant = mix(fg, bg, 0.22)
    error = push(e_main, cont, extreme, 4.5)

    roles = [
        ("primary", primary),
        ("on_primary", on_primary),
        ("primary_container", primary_container),
        ("on_primary_container", on_primary_container),
        ("secondary_container", secondary_container),
        ("on_secondary_container", on_secondary_container),
        ("surface", surface),
        ("surface_container_lowest", lowest),
        ("surface_container_low", low),
        ("surface_container", cont),
        ("surface_container_high", high),
        ("surface_container_highest", highest),
        ("on_surface", on_surface),
        ("on_surface_variant", on_surface_variant),
        ("outline", outline),
        ("outline_variant", outline_variant),
        ("error", error),
        ("scrim", BLACK),
    ]
    return tid, name, dark, roles


def hexs(c):
    return "0x%02x%02x%02x" % c


def main():
    folder = sys.argv[1]
    themes = [convert(os.path.join(folder, f)) for f in sorted(os.listdir(folder)) if f.endswith(".js")]
    themes.sort(key=lambda t: t[1].lower())
    out = []
    out.append("// @generated by tools/mui_themes.py from mui-theme-collection 1.0.3")
    out.append("// (MIT, https://github.com/zenzjtech/mui-theme-collection). Don't edit by hand.")
    out.append("")
    out.append("use super::{Roles, ThemeDef};")
    out.append("")
    out.append("pub const THEMES: &[ThemeDef] = &[")
    for tid, name, dark, roles in themes:
        out.append("    ThemeDef {")
        out.append(f"        id: {json.dumps(tid)},")
        out.append(f"        name: {json.dumps(name, ensure_ascii=False)},")
        out.append(f"        dark: {'true' if dark else 'false'},")
        out.append("        roles: Roles {")
        for k, v in roles:
            out.append(f"            {k}: {hexs(v)},")
        out.append("        },")
        out.append("    },")
    out.append("];")
    print("\n".join(out))


if __name__ == "__main__":
    main()
