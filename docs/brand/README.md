# Fairshare Brand Kit

![Fairshare](logo/svg/fairshare-lockup.svg)

The mark is Two Coins: a white coin and a mint coin overlapping on a flat teal tile, with a thin gap where the mint coin sits in front. Two people, one shared amount.

## What's Inside

| Folder | Files |
| --- | --- |
| `logo/svg`, `logo/png` | `fairshare-icon` (main mark), `-icon-light`, `-icon-on-dark`, `-lockup`, `-lockup-white`, `-wordmark`, `-wordmark-white`, `-monochrome`, `-monochrome-white`. PNGs are 2x. |
| `icons` | `favicon.ico` (16, 32, 48), `favicon.svg`, `favicon-dark.svg`, `icon-16` to `icon-1024`, `icon-light-*`, `apple-touch-icon-180.png` and `.svg`, `android-chrome-192` and `-512`, `maskable-192`, `-512` and `maskable.svg`, `monochrome-432.png`, `site.webmanifest` |
| `social` | `github-avatar-500` (SVG and PNG), `banner-1280x640` and `banner-dark-1280x640` (SVG and PNG) |
| `colors` | `palette.css` (light-dark pairs), `tokens.json`, `palette.svg` and `palette.png` |
| `scripts` | `build.py`, which writes every file above |

## Quick Use

```html
<link rel="icon" href="/favicon.ico" sizes="48x48" />
<link rel="icon" href="/favicon.svg" type="image/svg+xml" />
<link rel="apple-touch-icon" href="/apple-touch-icon-180.png" />
<link rel="manifest" href="/site.webmanifest" />
<meta name="theme-color" content="#0E7C66" />
```

Import `colors/palette.css` and use the `--fairshare-*` variables. They switch with the system theme through `light-dark()`.

## Colours

| Token | Light | Dark | Use | Contrast on canvas |
| --- | --- | --- | --- | --- |
| `canvas` | `#F5FAF7` | `#0B1210` | Page background | - |
| `surface` | `#FFFFFF` | `#141D1A` | Cards, panels | - |
| `line` | `#D9DED9` | `#2B322E` | Dividers | - |
| `fg` | `#141815` | `#EEF2EE` | Body text, titles | 17.0 / 16.8 |
| `muted` | `#525B55` | `#A9B3AC` | Secondary text | 6.7 / 8.8 |
| `accent` | `#0E7C66` | `#9DEBCF` | Primary buttons, links, active tab | 4.9 / 13.7 |
| `on-accent` | `#FFFFFF` | `#0B1210` | Text on accent | 5.1 / 13.7 on accent |
| `mint` | `#9DEBCF` | `#9DEBCF` | Highlights, shapes only | - |

Logo only: tile `#0E7C66`, coin `#FFFFFF`, mint coin `#9DEBCF`, tile on dark `#12907A`.

## Fonts

- Wordmark: Inter Bold, converted to outlines, so the SVGs need no font.
- Headings: Manrope ExtraBold, falling back to Inter.
- Body: Inter.

## Rules

- Keep the tile flat: no gradient, rings, glow or shadow.
- Keep clear space of at least a quarter of the tile around the mark.
- Use `-icon-on-dark` or the white variants on dark backgrounds, and the monochrome marks where only one colour prints.
- Do not recolour the coins, rotate the mark or change the gap between the coins.
- Never set mint text on a light background; it fails contrast.

## Rebuilding

```bash
python3 docs/brand/scripts/build.py
```

Needs Pillow and fontTools, and reads Inter Bold from `packages/client/assets/fonts`. Commit the output.

## In the Apps

`make brand` rebuilds the kit and copies or renders the icons and link preview of the web and Android apps from it. Two places draw the mark by hand from the same geometry, so change them with it: `packages/client/lib/core/widgets/logo.dart` and `res/drawable/logo_mark.xml` with `ic_notification.xml` in `apps/apk`.

## Trademark

The Fairshare™ name and logo are trademarks of this project. The repository's license does not cover them or the image files in this folder, and nobody may use them for another project. See [TRADEMARKS.md](../../TRADEMARKS.md).
