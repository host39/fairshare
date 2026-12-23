#!/usr/bin/env python3
"""Builds the Fairshare brand kit in docs/brand from one design: the Two
Coins mark, a white coin and a mint coin overlapping on a flat teal tile.
Run from the repository root after changing the design; commit the output.

    python3 docs/brand/scripts/build.py

Needs Pillow and fontTools. The wordmark is Inter Bold (packages/client),
converted to outlines so the SVGs need no font.
"""
import json
import os

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
BRAND = os.path.join(ROOT, "docs", "brand")
FONT = os.path.join(ROOT, "packages", "client", "assets", "fonts", "Inter-Bold.ttf")
NAME = "Fairshare"
SLUG = "fairshare"

TEAL = "#0E7C66"
WHITE = "#FFFFFF"
MINT = "#9DEBCF"
INK = "#141815"
LIGHT_BG = "#F5FAF7"
DARK_BG = "#0B1210"

# Logo variants: tile colour (None = transparent) and the two coins.
VARIANTS = {
    "icon": (TEAL, WHITE, MINT),
    "icon-light": ("#E3F5EE", TEAL, "#3FB892"),
    "icon-on-dark": ("#12907A", WHITE, MINT),
    "monochrome": (None, TEAL, TEAL),
    "monochrome-white": (None, WHITE, WHITE),
}

# The mark on a 128 grid: two coins of radius 30; the left one is cut by a
# circle of radius 34 around the right one, which leaves the gap between them.
LEFT, RIGHT, R, CUT, RX = (48, 64), (80, 64), 30, 34, 28

TOKENS = {
    "canvas": ("#F5FAF7", "#0B1210", "Page background"),
    "surface": ("#FFFFFF", "#141D1A", "Cards, panels"),
    "line": ("#D9DED9", "#2B322E", "Dividers"),
    "fg": ("#141815", "#EEF2EE", "Body text, titles"),
    "muted": ("#525B55", "#A9B3AC", "Secondary text"),
    "accent": ("#0E7C66", "#9DEBCF", "Primary buttons, links, active tab"),
    "on-accent": ("#FFFFFF", "#0B1210", "Text on accent"),
    "mint": ("#9DEBCF", "#9DEBCF", "Highlights (shapes only)"),
}


def luminance(hex_color):
    rgb = [int(hex_color[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    lin = [c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4 for c in rgb]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def contrast(a, b):
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def mark_svg(tile, left, right, full_bleed=False, scale=1.0, uid="m"):
    """The mark's SVG body on the 128 grid."""
    parts = []
    if tile:
        parts.append(f'<rect width="128" height="128"{"" if full_bleed else f" rx=\"{RX}\""} fill="{tile}"/>')
    inner = (
        f'<defs><mask id="{uid}" maskUnits="userSpaceOnUse" x="0" y="0" width="128" height="128">'
        f'<rect width="128" height="128" fill="#fff"/><circle cx="{RIGHT[0]}" cy="{RIGHT[1]}" r="{CUT}" fill="#000"/></mask></defs>'
        f'<circle cx="{LEFT[0]}" cy="{LEFT[1]}" r="{R}" fill="{left}" mask="url(#{uid})"/>'
        f'<circle cx="{RIGHT[0]}" cy="{RIGHT[1]}" r="{R}" fill="{right}"/>'
    )
    if scale != 1.0:
        off = 64 * (1 - scale)
        inner = f'<g transform="translate({off:g} {off:g}) scale({scale:g})">{inner}</g>'
    parts.append(inner)
    return "".join(parts)


def svg(w, h, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" width="{w:g}" height="{h:g}" role="img">'
            f'<title>{NAME}</title>{body}</svg>\n')


def wordmark_path(size):
    """The name as one outlined path at font size `size`, baseline at 0.
    Returns (path data, advance width, cap height)."""
    font = TTFont(FONT)
    upm = font["head"].unitsPerEm
    cmap, glyphs, hmtx = font.getBestCmap(), font.getGlyphSet(), font["hmtx"]
    k = size / upm
    pen = SVGPathPen(glyphs)
    x = 0
    for ch in NAME:
        name = cmap[ord(ch)]
        glyphs[name].draw(TransformPen(pen, (k, 0, 0, -k, x, 0)))
        x += hmtx[name][0] * k
    cap = font["OS/2"].sCapHeight * k
    return pen.getCommands(), x, cap


def write(rel, text):
    path = os.path.join(BRAND, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)


# Raster drawing with Pillow, from the same geometry, supersampled.
SS = 8


def hex_rgba(c):
    return tuple(int(c[i:i + 2], 16) for i in (1, 3, 5)) + (255,)


def draw_mark(img, x, y, size, tile, left, right, full_bleed=False, scale=1.0):
    """Draws the mark into img (RGBA, already supersampled) at x, y, size."""
    u = size / 128
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    if tile:
        box = (x, y, x + size - 1, y + size - 1)
        if full_bleed:
            d.rectangle(box, fill=hex_rgba(tile))
        else:
            d.rounded_rectangle(box, radius=RX * u, fill=hex_rgba(tile))
    s = scale
    off = 64 * (1 - s)

    def pt(p):
        return x + (off + p[0] * s) * u, y + (off + p[1] * s) * u

    def disc(c, r):
        cx, cy = pt(c)
        rr = r * s * u
        return (cx - rr, cy - rr, cx + rr, cy + rr)

    m = Image.new("L", img.size, 0)
    ImageDraw.Draw(m).ellipse(disc(LEFT, R), fill=255)
    ImageDraw.Draw(m).ellipse(disc(RIGHT, CUT), fill=0)
    layer.paste(Image.new("RGBA", img.size, hex_rgba(left)), (0, 0), m)
    ImageDraw.Draw(layer).ellipse(disc(RIGHT, R), fill=hex_rgba(right))
    img.alpha_composite(layer)


def raster_mark(px, tile, left, right, full_bleed=False, scale=1.0, bg=None):
    size = px * SS
    img = Image.new("RGBA", (size, size), hex_rgba(bg) if bg else (0, 0, 0, 0))
    draw_mark(img, 0, 0, size, tile, left, right, full_bleed, scale)
    return img.resize((px, px), Image.LANCZOS)


def save_png(rel, img):
    path = os.path.join(BRAND, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, optimize=True)


def text_layer(w, h, size, color, tx, ty):
    """The name in Inter Bold at font size `size` (pixels of this canvas),
    baseline at (tx, ty): the same glyphs as the outlined SVG path."""
    from PIL import ImageFont
    out = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(out).text((tx, ty), NAME, font=ImageFont.truetype(FONT, round(size)), fill=hex_rgba(color), anchor="ls")
    return out


def main():
    # Logo marks.
    for name, (tile, left, right) in VARIANTS.items():
        write(f"logo/svg/{SLUG}-{name}.svg", svg(128, 128, mark_svg(tile, left, right)))
        save_png(f"logo/png/{SLUG}-{name}.png", raster_mark(256, tile, left, right))

    # Wordmark and lockup: Inter Bold at 64, outlined.
    word, adv, cap = wordmark_path(64)
    pad = 4
    ww, wh = adv + 2 * pad, 100
    base = (wh + cap) / 2
    for suffix, color in (("", INK), ("-white", WHITE)):
        write(f"logo/svg/{SLUG}-wordmark{suffix}.svg",
              svg(ww, wh, f'<path transform="translate({pad} {base:.2f})" d="{word}" fill="{color}"/>'))
        lw = 128 + 28 + adv + pad
        lb = (128 + cap) / 2
        write(f"logo/svg/{SLUG}-lockup{suffix}.svg",
              svg(lw, 128, mark_svg(TEAL, WHITE, MINT, uid="l") + f'<path transform="translate(156 {lb:.2f})" d="{word}" fill="{color}"/>'))
        # PNGs at 2x.
        for kind, w, h, tx, ty, with_mark in (("wordmark", ww, wh, pad, base, False), ("lockup", lw, 128, 156, lb, True)):
            W, H = round(w * 2 * SS), round(h * 2 * SS)
            img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
            if with_mark:
                draw_mark(img, 0, 0, 128 * 2 * SS, TEAL, WHITE, MINT)
            img.alpha_composite(text_layer(W, H, 64 * 2 * SS, color, tx * 2 * SS, ty * 2 * SS))
            save_png(f"logo/png/{SLUG}-{kind}{suffix}.png", img.resize((round(w * 2), round(h * 2)), Image.LANCZOS))

    # Icons.
    tile, left, right = VARIANTS["icon"]
    lt = VARIANTS["icon-light"]
    for px in (16, 32, 48, 64, 128, 256, 512, 1024):
        save_png(f"icons/icon-{px}.png", raster_mark(px, tile, left, right))
        save_png(f"icons/icon-light-{px}.png", raster_mark(px, *lt))
    write("icons/favicon.svg", svg(128, 128, mark_svg(tile, left, right)))
    write("icons/favicon-dark.svg", svg(128, 128, mark_svg(*VARIANTS["icon-on-dark"])))
    raster_mark(256, tile, left, right).save(os.path.join(BRAND, "icons/favicon.ico"), sizes=[(16, 16), (32, 32), (48, 48)])
    write("icons/apple-touch-icon.svg", svg(128, 128, mark_svg(tile, left, right, full_bleed=True)))
    save_png("icons/apple-touch-icon-180.png", raster_mark(180, tile, left, right, full_bleed=True).convert("RGB"))
    for px in (192, 512):
        save_png(f"icons/android-chrome-{px}.png", raster_mark(px, tile, left, right))
        save_png(f"icons/maskable-{px}.png", raster_mark(px, tile, left, right, full_bleed=True, scale=0.8))
    write("icons/maskable.svg", svg(128, 128, mark_svg(tile, left, right, full_bleed=True, scale=0.8)))
    save_png("icons/monochrome-432.png", raster_mark(432, None, WHITE, WHITE, scale=0.8))
    manifest = {
        "name": NAME, "short_name": NAME,
        "icons": [
            {"src": "/android-chrome-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any"},
            {"src": "/android-chrome-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any"},
            {"src": "/maskable-192.png", "sizes": "192x192", "type": "image/png", "purpose": "maskable"},
            {"src": "/maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable"},
            {"src": "/monochrome-432.png", "sizes": "432x432", "type": "image/png", "purpose": "monochrome"},
        ],
        "theme_color": TEAL, "background_color": LIGHT_BG, "display": "standalone",
    }
    write("icons/site.webmanifest", json.dumps(manifest, indent=2) + "\n")

    # Social: avatar and banners.
    write("social/github-avatar-500.svg", svg(128, 128, mark_svg(tile, left, right, full_bleed=True, scale=0.85)))
    save_png("social/github-avatar-500.png", raster_mark(500, tile, left, right, full_bleed=True, scale=0.85).convert("RGB"))
    big, badv, bcap = wordmark_path(120)
    icon_px = 200
    total = icon_px + 48 + badv
    x0 = (1280 - total) / 2
    y0 = (640 - icon_px) / 2
    bb = 320 + bcap / 2
    for suffix, bg, color, mark in (("", LIGHT_BG, INK, VARIANTS["icon"]), ("-dark", DARK_BG, WHITE, VARIANTS["icon-on-dark"])):
        body = (f'<rect width="1280" height="640" fill="{bg}"/>'
                f'<g transform="translate({x0:.2f} {y0:.2f}) scale({icon_px / 128:g})">{mark_svg(*mark, uid="b")}</g>'
                f'<path transform="translate({x0 + icon_px + 48:.2f} {bb:.2f})" d="{big}" fill="{color}"/>')
        write(f"social/banner{suffix}-1280x640.svg", svg(1280, 640, body))
        W, H = 1280 * 2, 640 * 2
        img = Image.new("RGBA", (W, H), hex_rgba(bg))
        draw_mark(img, round(x0 * 2), round(y0 * 2), icon_px * 2, *mark)
        img.alpha_composite(text_layer(W, H, 120 * 2, color, (x0 + icon_px + 48) * 2, bb * 2))
        save_png(f"social/banner{suffix}-1280x640.png", img.resize((1280, 640), Image.LANCZOS).convert("RGB"))

    # Colours.
    css = ["/* Fairshare brand kit. Colour tokens as light-dark() pairs. */", ":root {", "  color-scheme: light dark;"]
    tokens = {"color": {}}
    for key, (light, dark, use) in TOKENS.items():
        entry = {"light": light, "dark": dark, "usage": use}
        note = ""
        if key in ("fg", "muted", "accent"):
            entry["contrast"] = f"{contrast(light, TOKENS['canvas'][0]):.1f} / {contrast(dark, TOKENS['canvas'][1]):.1f}"
            note = f" /* {entry['contrast']} */"
        if key == "on-accent":
            entry["contrast"] = f"{contrast(light, TOKENS['accent'][0]):.1f} / {contrast(dark, TOKENS['accent'][1]):.1f}"
            note = f" /* {entry['contrast']} */"
        tokens["color"][key] = entry
        css.append(f"  --{SLUG}-{key}: light-dark({light.lower()}, {dark.lower()});{note}")
    css += [f'  --{SLUG}-font-heading: "Manrope", "Inter", system-ui, sans-serif;',
            f'  --{SLUG}-font-body: "Inter", system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;', "",
            "  /* Logo only */", f"  --{SLUG}-logo-tile: {TEAL.lower()};", f"  --{SLUG}-logo-coin: {WHITE.lower()};",
            f"  --{SLUG}-logo-mint: {MINT.lower()};", f"  --{SLUG}-logo-tile-on-dark: #12907a;", "}", ""]
    write("colors/palette.css", "\n".join(css))
    tokens["logo"] = {"tile": TEAL, "coin": WHITE, "mint": MINT, "tile-on-dark": "#12907A"}
    tokens["font"] = {"wordmark": "Inter Bold (outlined)", "heading": "Manrope ExtraBold", "body": "Inter"}
    write("colors/tokens.json", json.dumps(tokens, indent=2) + "\n")
    sw = list(TOKENS.items())
    cell = 120
    body = '<rect width="%d" height="300" fill="#FFFFFF"/>' % (cell * len(sw))
    for i, (key, (light, dark, _)) in enumerate(sw):
        body += f'<rect x="{i * cell}" y="0" width="{cell}" height="130" fill="{light}"/><rect x="{i * cell}" y="130" width="{cell}" height="130" fill="{dark}"/>'
    write("colors/palette.svg", svg(cell * len(sw), 260, body))
    img = Image.new("RGB", (cell * len(sw) * 2, 520), "#FFFFFF")
    d = ImageDraw.Draw(img)
    for i, (key, (light, dark, _)) in enumerate(sw):
        d.rectangle((i * cell * 2, 0, (i + 1) * cell * 2 - 1, 259), fill=light)
        d.rectangle((i * cell * 2, 260, (i + 1) * cell * 2 - 1, 519), fill=dark)
    save_png("colors/palette.png", img)


if __name__ == "__main__":
    main()
