# Fairshare Client

The Flutter package behind every Fairshare app: all screens, the on-device store, sync and assets. The runnable apps are thin shells in [`apps/apk`](../../apps/apk), [`apps/ios`](../../apps/ios) and [`apps/web`](../../apps/web), so **iOS, Android and the web** share one codebase. It works in two modes, chosen on the first screen:

| Mode | What it means |
| ---- | ------------- |
| Use on this device | No account. Data stays on the device (IndexedDB in the browser, a file on phones). Backups export to a JSON file. |
| Connect to a server | Email sign-in (a code or a link, no password) to a Fairshare server that you or a friend hosts. Needed only to sync between devices, share with others and get emails. |

A signed-in account can be [end-to-end encrypted](../../docs/encryption.md). The app then keeps its records in an encrypted on-device store, uses the rules of on-device mode, and syncs sealed records (`lib/core/sealed`).

The app speaks the contract in [docs/API.md](../../docs/API.md).

## Requirements

- Flutter stable 3.50+ (Dart 3.14+)
- Rust, which builds [`packages/vault`](../vault) for phones and tests by itself. Add the phone's targets once, such as `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`
- Xcode for iOS, Android Studio / SDK for Android

## Run

```bash
flutter pub get                      # once, at the repository root (Dart workspace)

# Web (Chrome). When the backend serves the built app, the server defaults
# to the page origin, so nothing needs configuring.
make vault                            # the encryption module, once
cd apps/web && flutter run -d chrome

# iOS simulator
open -a Simulator
cd apps/ios && flutter run

# Android emulator or device
cd apps/apk && flutter run
```

To connect, pick **Connect to a server** and enter the server address (for example `https://fairshare.example.com`). On a phone talking to a backend on your computer, use your computer's LAN address (`http://192.168.1.20:3000`); the Android emulator reaches the host as `http://10.0.2.2:3000`.

## Build

```bash
make web-build                                                    # output: apps/web/build/web
make ipa                                                          # iOS, unsigned, for AltStore
cd apps/apk && flutter build appbundle                            # Android
```

The web build uses clean path URLs (`/groups/<id>`). Whatever serves `build/web` must fall back to `index.html` for unknown non-API paths.

## Checks

```bash
cd packages/client
dart format --output=none --set-exit-if-changed lib test
flutter analyze
flutter test
```

The split and balance rules live in [`packages/ledger`](../ledger); `cd packages/ledger && dart test` runs `spec/vectors.json` (shared with the Rust tests) against them.

An opt-in end-to-end test imports on-device data into a real server and checks that the server's balances match the device's exactly:

```bash
make app-e2e
```

It starts the server with a database of its own (`DATABASE_URL` names the PostgreSQL server) and catches its emails.

## Architecture

Feature-first with clean layering, mirroring the backend's domain design. The money rules are a separate pure-Dart package, [`packages/ledger`](../ledger) (Normalize for every split method, Allocate, Nets, Pairwise, Simplify, sheets, recurrence).

```text
lib/
  main.dart                 ProviderScope + app
  app/                      app.dart, router.dart (redirects, deep links), shell.dart
                            (bottom bar on phones, rail + two panes ≥ 700px)
  core/
    mode.dart               byMode (picks a repository per mode), the on-device ledger
    ledger.dart             ledgerVersionProvider, refreshLedger, changeLedger
    routes.dart             route paths
    api/                    ApiClient (bearer token, envelopes, error envelope), ApiError
    auth/                   Session + AppMode (unset / local / connected), LocalStore
    config/                 AppConfig, server config provider, bundled local catalog
    models/                 User, Me, Balance, Debt, JsonMap
    money/                  Money.format / parse / toPlain (integers in minor units only)
    paging/                 PageResult, PagedNotifier (infinite scroll)
    storage/                sembast database, LocalLedger (on-device records), response cache
    sync/                   Outbox (offline writes), OutboxSync, reachability
    utils/                  dates, web download helper
    theme/                  theme, accent colours, balance colours, theme settings
    widgets/                avatars, balance text, amount field, pickers, skeletons, states,
                            logo, wide-layout breakpoint
  features/<feature>/
    domain/                 models + abstract repository interfaces (plain Dart: no Flutter,
                            no HTTP, no storage)
    data/                   local_* (on-device), remote_* (HTTP), offline_* (outbox wrapper),
                            providers.dart (the feature's repository providers)
    presentation/           screens, widgets, Riverpod providers
```

Features: `auth` (welcome, on-device setup, server sign-in), `sync` (import to an account, backups), `dashboard`, `groups` (list, detail with expenses / balances / stats tabs, settings), `friends`, `expenses` (editor with all split methods, detail with comments and receipt, settle up), `activity`, `account` (profile, preferences, API tokens for MCP), `receipts` (AI scan, AI quick add).

### Modes and Sync

- **On-device**: every repository has a `local_*` implementation over sembast. Records use the API's shapes; balances, debts, stats and recurring expenses are computed with `packages/ledger` (`fairshare_ledger`), so results match the server exactly. Comments, receipts, AI and API tokens need a server and say so.
- **Connecting later**: signing in from on-device mode offers to upload everything (`POST /api/v1/import`), then rewrites local ids with the server's people map. The local copy stays until removed in Account.
- **Connected and offline**: GET responses are cached for offline reading. Creating, editing and deleting expenses, recording payments and creating groups queue in a persisted outbox with client ids and replay in order; the server wins when it rejects a change. A bar shows "N changes waiting to sync".

### Rules

- Layers point one way: `core` <- `features` <- `app`. `core` imports no feature and not the app; features never import `app/`; only `app/` imports the router. A feature's `domain/` is plain Dart and imports no `data/`, `presentation/` or `platform/` code, not even through what it imports. A feature uses another feature only through its `domain/`, its `data/providers.dart` and its `presentation/` providers and widgets, never its data implementations. `test/architecture_test.dart` enforces these rules.
- Screens and providers depend on the **domain interfaces** only. Each feature's `data/providers.dart` is the one place that picks its implementation for the current mode, with `byMode` from `core/mode.dart`.
- A provider that shows ledger data (balances, expenses, groups, friends, activity, categories) watches `ledgerVersionProvider` where it is defined; `refreshLedger` and `changeLedger` bump it after a change, so every such provider refetches.
- Money is always an `int` in minor units plus a currency code. Doubles are used only to draw charts; formatting uses integer arithmetic.
- `domain/split_calculator.dart` mirrors the server's split rules for live previews; the server stays authoritative.
- State: `flutter_riverpod` (no code generation). Forms use a `ChangeNotifier` (`ExpenseForm`) so their rules are unit tested without widgets.
