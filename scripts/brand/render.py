#!/usr/bin/env python3
"""Puts the brand kit (docs/brand) into the apps: icons, launch images and the
link preview. Run from the repository root after rebuilding the kit with
docs/brand/scripts/build.py; the outputs are committed.

    python3 scripts/brand/render.py

Needs Pillow and fontTools. The Android mark is a vector drawn by hand from the
same geometry, in res/drawable/logo_mark.xml and ic_notification.xml.
"""
import json
import os
import shutil
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "docs", "brand", "scripts"))
sys.dont_write_bytecode = True

from build import BRAND, VARIANTS, WHITE, raster_mark  # noqa: E402

WEB = os.path.join(ROOT, "apps/web/web")
RES = os.path.join(ROOT, "apps/apk/android/app/src/main/res")
IOS = os.path.join(ROOT, "apps/ios/ios/Runner/Assets.xcassets")

# Files the web app takes from the kit as they are.
WEB_FILES = {
    "icons/favicon.svg": "favicon.svg",
    "icons/favicon-dark.svg": "favicon-dark.svg",
    "icons/icon-32.png": "favicon.png",
    "icons/android-chrome-192.png": "icons/Icon-192.png",
    "icons/android-chrome-512.png": "icons/Icon-512.png",
    "icons/maskable-192.png": "icons/Icon-maskable-192.png",
    "icons/maskable-512.png": "icons/Icon-maskable-512.png",
    "icons/apple-touch-icon-180.png": "icons/apple-touch-icon.png",
    "social/banner-1280x640.png": "social.png",
}


def main():
    icon = VARIANTS["icon"]

    for source, target in WEB_FILES.items():
        shutil.copyfile(os.path.join(BRAND, source), os.path.join(WEB, target))
    # Browsers use only the alpha of a notification badge.
    raster_mark(96, None, WHITE, WHITE, scale=1.25).save(os.path.join(WEB, "icons/badge-96.png"), optimize=True)

    # Launcher icons before Android 8. Later versions use the vector.
    for density, px in {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}.items():
        raster_mark(px, *icon).save(os.path.join(RES, f"mipmap-{density}", "ic_launcher.png"), optimize=True)

    # iOS rounds the icons itself and refuses transparency.
    appicon = os.path.join(IOS, "AppIcon.appiconset")
    with open(os.path.join(appicon, "Contents.json")) as f:
        images = json.load(f)["images"]
    for item in images:
        px = round(float(item["size"].split("x")[0]) * int(item["scale"][0]))
        raster_mark(px, *icon, full_bleed=True).convert("RGB").save(os.path.join(appicon, item["filename"]), optimize=True)
    for name, px in {"LaunchImage.png": 96, "LaunchImage@2x.png": 192, "LaunchImage@3x.png": 288}.items():
        raster_mark(px, *icon).save(os.path.join(IOS, "LaunchImage.imageset", name), optimize=True)


if __name__ == "__main__":
    main()
