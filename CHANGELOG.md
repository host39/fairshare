# Changelog

Notable changes for people who use or run Fairshare. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- A server in Rust, with everything the Go server did for groups, expenses, payments, recurring expenses, imports, receipts, AI drafts, notifications and MCP ([coverage](docs/product/coverage.md)).
- Sign-in through [RSAuth](https://github.com/atb00ker/rsauth): codes by email, and optionally passwords, passkeys or your own OpenID Connect provider. People see their sessions and can end them.
- Access tokens have scopes and an expiry.
- The link in the sign-in email signs in to the web app, and the first person on a new server can become its administrator there.
- End-to-end encryption for a whole account, off by default, with a key of its own for each shared group ([how it works](docs/encryption.md)). Turn it on in Account.
- The web app opens without a connection after the first visit. Before, only its data was there offline.
- `deploy/compose.yml`, one setup with optional HTTPS and nightly backups.

### Fixed

- Uploading on-device data works when an expense names someone who left its group.
- Attaching or scanning a receipt works in the web app. The server's content security policy blocked it.
- With large text on a small phone, balances, dates and statistics no longer run out of their rows, and the box for describing an expense scrolls.

### Security

- An import can no longer add a comment in the name of another person with an account.
- Encrypted accounts hold against a server that names another account, sends old copies of records, lets a removed member write, or was restored from a backup ([details](docs/encryption.md#a-server-that-lies)).
- A device follows the end of encryption only after the person confirms it, also when the server shows a proof. Turning encryption off costs one confirmation on each other device.
- Nobody is in an encrypted group before their own device accepted its key. Whoever left has to ask again before they can be let in.
- A request that is held open until after a sign-out changes nothing.
- Sign-ins are made for the server's own address, so they cannot be passed on to another server.

### Changed

- See [BRANDING.md](BRANDING.md) for logo and icon permissions, including reuse in forks.
- There is no iPhone app, and none is planned: releases no longer have an unsigned `.ipa`. Apple makes it too hard to install an app without a paid developer account. The web app still works in a browser on an iPhone.
- The apps are called Fairshare and have the flat Two Coins logo: the coins alone in the app and the browser tab, and on a teal square as the app icon. The Android app has a new identifier (`dev.fairshare.app`), so it installs beside an earlier build. Backups made by an earlier build cannot be restored.
- A newer RSAuth changed the sign-in tables, so a database made by an earlier build of the Rust server must be created again. The server and the apps have to be updated together.
- An `AUTH_*` setting that nothing uses stops the start, such as a setting of a sign-in method that is off.
- The first administrator needs the setup token (`AUTH_SETUP_TOKEN`) instead of `ADMIN_EMAIL`.
- Most settings have new names ([docs/env.md](docs/env.md)).
- An expense can no longer be changed after someone in it left the group.
- Releases have no server for macOS for now. It comes back, for Apple silicon and Intel, shortly before the first stable release.

### Removed

- The Go server. It is on the branch `v1`.
- AWS Lambda and Google Cloud Run, with `SERVERLESS`, `JOBS_SECRET` and `SECRETS_ARN` ([ADR-010](docs/adr/010-hosting.md)).
- The administration tools for assistants ([ADR-004](docs/adr/004-mcp-server.md)).

### Upgrade Notes

- Start with an empty database. Nothing reads the Go server's data.
- Remove `AUTH_*` settings that nothing uses. The server names them when it does not start.
- Set `AUTH_PUBLIC_URL` only when the apps reach the server at another address than `BASE_URL`.
