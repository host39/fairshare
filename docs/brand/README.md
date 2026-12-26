# Split Spends Brand Kit

The brand for **Split Spends**, the app for splitting shared costs with friends and family (repo `host39/fairshare`).

The logo is **Two Coins**: two overlapping coins, used on their own with no box. A square version, with the coins on a teal tile, is there for places that only take a square picture.

## What's Inside

- `logo/svg` and `logo/png`: every form of the logo.
  - `split-spends-icon`: the main logo, the coins alone, for light backgrounds. `-on-dark` is for dark backgrounds.
  - `split-spends-icon-square`: the coins on a teal tile, for places that need a square. `-square-light` is on a light tile.
  - `split-spends-lockup`: the coins plus wordmark. Use this wherever there is room. `-white` is for dark backgrounds.
  - `split-spends-wordmark`: "Split Spends" alone, in Inter Display Bold converted to outlines (no font needed). `-white` is for dark backgrounds.
  - `split-spends-monochrome`: one colour on transparent, for themed icons, pinned tabs and print. `-white` is for dark backgrounds.
- `icons`: the coins alone from 16 to 1024 px (`icon-*`), the square version at the same sizes (`icon-square-*`), and `favicon.ico` (16, 32, 48), `favicon.svg` (follows light and dark) and `favicon-dark.svg`. `apple-touch-icon`, `android-chrome-*`, `maskable*` use the square version, because phones need a filled square. Also `monochrome-432.png` and a `site.webmanifest`.
- `social`: `github-avatar-500` (square) and `banner-1280x640` (repo social preview, README header), plus a dark banner.
- `colors`: `palette.css` (CSS variables as light-dark() pairs), `tokens.json`, `palette.svg` and `palette.png`.

## Quick Use

Repo social preview: Settings, General, Social preview, upload `social/banner-1280x640.png`.

README header (paths assume the kit sits in `docs/brand/`):

```html
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo/svg/split-spends-lockup-white.svg">
    <img alt="Split Spends" src="docs/brand/logo/svg/split-spends-lockup.svg" width="280">
  </picture>
</p>
```

Website `<head>`:

```html
<link rel="icon" href="/favicon.ico" sizes="any">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon-180.png">
<link rel="manifest" href="/site.webmanifest">
```

## Colours

Contrast is WCAG 2.x, against the canvas for text tokens and against accent-strong for on-accent.

| Token | Light | Dark | Use | Contrast |
| --- | --- | --- | --- | --- |
| canvas | #F5FAF7 | #0C1412 | Page background | - |
| surface | #FFFFFF | #14201C | Cards, expense rows | - |
| line | #D9E7E0 | #2A3A35 | Dividers | - |
| fg | #10302A | #EAF4F0 | Body text, titles | 13.5 / 16.6 |
| muted | #4E6660 | #A2B8B1 | Secondary text | 5.9 / 8.9 |
| accent | #0E7C66 | #9DEBCF | Balances, chips (shapes only) | - |
| accent-strong | #0E7C66 | #9DEBCF | Primary button fill | - |
| on-accent | #FFFFFF | #0C1412 | Text on accent-strong | 5.1 / 13.5 |
| accent-text | #0B6B58 | #9DEBCF | Links, active tab | 6.1 / 13.5 |
| owed | #0B6B58 | #9DEBCF | You are owed | 6.1 / 13.5 |
| owe | #A8322A | #F0918A | You owe | 6.3 / 8.1 |

## Fonts

Manrope for headings and Inter for body text. The wordmark is Inter Display Bold, already outlined. All are under the SIL Open Font License; ship them as local `woff2` files in the app rather than loading them from a font service.

## Rules

- Use the coins alone by default. Use the square version only where a square picture is required.
- Coin colours: #0E7C66 and #3CC79A on light backgrounds, #FFFFFF and #9DEBCF on dark ones. The square version keeps #FFFFFF and #9DEBCF on teal.
- Clear space around the logo is at least a quarter of its height.
- Smallest sizes: coins 16 px wide, lockup 120 px wide.
- The darker or white coin is always on the left, with the mint coin overlapping it.
- In text, write "Split Spends" with both words capitalised.
- Use the files as they are: no stretching, rotating, outlines, shadows or gradients.

## In the Apps

The app is called Fairshare. The kit's file names, wordmarks, lockups, banners and `site.webmanifest` say Split Spends, so the apps and the repository README use only the coins, with the name beside them as text.

`make brand` copies or renders the icons and link preview of the web and Android apps from the kit. Two places draw the mark by hand from the same geometry, so change them with it: `packages/client/lib/core/widgets/logo.dart` and `res/drawable/logo_mark.xml` with `ic_notification.xml` in `apps/apk`.

## Branding Permissions

See [BRANDING.md](../../BRANDING.md) for logo and icon reuse, including in forks.
