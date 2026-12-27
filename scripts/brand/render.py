#!/usr/bin/env python3
"""Puts the brand kit (docs/brand) into the apps: icons and the link
preview. Run from the repository root after replacing files of the kit; the
outputs are committed.

    python3 scripts/brand/render.py

Needs Pillow. Two places draw the mark by hand from the same geometry:
packages/client/lib/core/widgets/logo.dart, and logo_mark.xml with
ic_notification.xml in the Android app's res/drawable.
"""
import os
import shutil

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BRAND = os.path.join(ROOT, "docs/brand")
WEB = os.path.join(ROOT, "apps/web/web")
RES = os.path.join(ROOT, "apps/apk/android/app/src/main/res")

# Files the web app takes from the kit as they are: the coins alone in the
# browser, the square version for installed apps.
WEB_FILES = {
    "icons/favicon.svg": "favicon.svg",
    "icons/favicon-dark.svg": "favicon-dark.svg",
    "icons/icon-32.png": "favicon.png",
    "logo/svg/split-spends-icon-square.svg": "icons/icon-square.svg",
    "icons/android-chrome-192.png": "icons/Icon-192.png",
    "icons/android-chrome-512.png": "icons/Icon-512.png",
    "icons/maskable-192.png": "icons/Icon-maskable-192.png",
    "icons/maskable-512.png": "icons/Icon-maskable-512.png",
    "icons/apple-touch-icon-180.png": "icons/apple-touch-icon.png",
    "social/banner-1280x640.png": "social.png",
}


def kit(path):
    return Image.open(os.path.join(BRAND, path)).convert("RGBA")


def badge():
    """The notification badge. Browsers use only its alpha."""
    mark = kit("logo/png/split-spends-monochrome-white.png")
    side = mark.width * 98 // 128
    edge = (mark.width - side) // 2
    return mark.crop((edge, edge, edge + side, edge + side)).resize((96, 96), Image.LANCZOS)


def main():
    for source, target in WEB_FILES.items():
        shutil.copyfile(os.path.join(BRAND, source), os.path.join(WEB, target))
    badge().save(os.path.join(WEB, "icons/badge-96.png"), optimize=True)

    # Launcher icons before Android 8. Later versions use the vector.
    square = kit("icons/icon-square-1024.png")
    for density, px in {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}.items():
        icon = square.resize((px, px), Image.LANCZOS)
        icon.save(os.path.join(RES, f"mipmap-{density}", "ic_launcher.png"), optimize=True)


if __name__ == "__main__":
    main()
