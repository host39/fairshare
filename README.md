<!-- markdownlint-disable MD033 MD041 -->

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/logo/svg/split-spends-icon-on-dark.svg">
  <img src="docs/brand/logo/svg/split-spends-icon.svg" width="88" height="88" alt="">
</picture>

# Fairshare

<a href="https://github.com/host39/fairshare/actions/workflows/code-quality.yml"><img src="https://github.com/host39/fairshare/actions/workflows/code-quality.yml/badge.svg" alt="CI"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Noncommercial-0F7B6C" alt="License: PolyForm Noncommercial"></a>
<img src="https://img.shields.io/badge/platforms-Android%20%7C%20Web-0F7B6C" alt="Platforms: Android, Web">

</div>

**Split bills with friends, flatmates and trips. Self-hosted, private, and every feature included.**

<p align="center">
  <img src="docs/images/hero.webp" alt="Fairshare on desktop and phone: a trip's expenses and its simplified settle-up plan" width="900">
</p>

Fairshare keeps track of who paid what and who owes whom, so shared costs never get awkward. It covers everything people use Splitwise for (groups, every kind of split, receipts, settling up) without a paid tier, ads or daily limits. Use it on your own, or run your own server so everyone in the group sees the same numbers.

## How It Works

1. **Start right away, no account.** Open the app on your phone or in a browser and choose *Use on this device*. Groups, expenses and balances stay on that device.
2. **Add expenses the way they really happened.** Split equally, by exact amounts, percentages, shares or adjustments, or item by item from a receipt with tax and tip. Several people can pay for one bill.
3. **Settle up with fewer payments.** Fairshare works out who owes whom, simplifies the debts in a group to the fewest transfers, and records payments when people pay each other back.
4. **Connect a server when you want to share.** Point the app at a Fairshare server that you or a friend hosts, sign in with a code sent to your email (no password), and your on-device data uploads in one step. From then on your friends see the same groups, get email notifications, and you can use it on all your devices.

## Features

- **Every split**: equal, exact, percent, shares, adjustment and itemized; multiple payers; recurring expenses.
- **Groups and friends**: trips, homes and couples, expenses outside groups, people added by name or email. Invite with a link or QR code.
- **Less typing**: each group has its own currency and an optional default split (rent 60/40), plus your own categories.
- **Clear money**: amounts are stored as exact integers, so balances always add up to the cent.
- **Nudges**: email and push notifications (web and Android, no Google account needed) and one-tap reminders to settle up.
- **Everything else**: comments, activity feed, search, charts, CSV export, undo delete, backup and restore, light and dark themes with your choice of colour, Gravatar pictures.
- **Works offline**: on-device mode needs no network; connected mode queues changes and syncs when you are back online.
- **Optional AI**: snap a receipt to split it line by line (receipts from abroad are converted to the group's currency), or type "dinner 60 paid by me split with Sam". Works with Claude or any OpenAI-compatible server, including local models.
- **AI assistants**: a built-in MCP server lets assistants such as Claude check balances and add expenses for you.
- **Small**: one server written in Rust, and PostgreSQL. Runs on a home server or a small VPS.

## Get Started

> **Status:** the server has just moved from Go to Rust, and nothing is released yet. The earlier server is on the branch [`v1`](https://github.com/host39/fairshare/tree/v1).

**Hosting a server.** With Docker and a domain:

```bash
git clone https://github.com/host39/fairshare && cd fairshare
cp deploy/.env.example deploy/.env    # then fill it in
docker compose -f deploy/compose.yml --profile https up -d --build
```

The [hosting guide](docs/HOSTING.md) has the rest: becoming the administrator, backups, your own proxy and a security checklist.

**Developing.** `make setup`, then `make dev-api`. See [docs/DEV.md](docs/DEV.md).

**Android app:** [`apps/apk`](apps/apk) builds it from the same code as the web app ([`packages/client`](packages/client/README.md)) with `make apk`.

## Documentation

| Need | Read |
| --- | --- |
| Hosting, backups and security | [docs/HOSTING.md](docs/HOSTING.md) |
| Settings | [docs/env.md](docs/env.md) |
| Data on the server and what encryption covers | [docs/server-data.md](docs/server-data.md) |
| MCP server for AI assistants | [docs/MCP.md](docs/MCP.md) |
| HTTP API | [docs/API.md](docs/API.md) |
| What Fairshare is for, and what is covered | [docs/product/](docs/product/) |
| Feature comparison with Splitwise | [docs/FEATURES.md](docs/FEATURES.md) |
| Development setup and code layout | [docs/DEV.md](docs/DEV.md) |
| Architecture decisions | [docs/adr/README.md](docs/adr/README.md) |
| What changed | [CHANGELOG.md](CHANGELOG.md) |

## License

Fairshare is source-available under the [PolyForm Noncommercial License 1.0.0](LICENSE).

- **Free for noncommercial use.** Use it, self-host it, change it and share it for personal, family, hobby, study and research use. Charities, schools, public research bodies and government institutions may use it too.
- **Commercial use needs permission.** Examples: running it as a paid or ad-supported service, bundling it into a commercial product, or using it inside a business. Ask for a commercial license by opening an issue at <https://github.com/host39/fairshare/issues>.

When you share copies or changed versions, include the license and the `Required Notice` line at the top of [LICENSE](LICENSE). Third-party components keep their own licenses (for example the bundled Inter and Noto fonts, under the SIL Open Font License in `packages/client/assets/fonts/` and `apps/web/web/fonts/fallback/`). Contributions are accepted under the same license.

See [BRANDING.md](BRANDING.md) for logo and icon reuse, including in forks.
