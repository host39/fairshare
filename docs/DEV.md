# Development

## Prerequisites

- [Rust](https://rustup.rs). `rust-toolchain.toml` picks the version
- Node.js 22 and [pnpm](https://pnpm.io) 10, for the tools in `package.json`
- Docker with Compose, for PostgreSQL and a mail catcher
- For the apps: Flutter as in `.flutter-version`, Android Studio for Android, Xcode for iOS

## First Run

```bash
make setup    # tools, apps/api/.env.local, PostgreSQL, Mailpit, database, seed
make dev-api  # http://localhost:3000, with the API to try at http://localhost:3000/ui
```

Sign-in codes arrive at [http://localhost:8025](http://localhost:8025), where Mailpit keeps every email the server sends. The setup token that makes you the administrator is in `apps/api/.env.local`. [HOSTING.md](HOSTING.md#with-docker) shows the three requests.

`make dev` also starts the web app on port 4000. Sign-in codes arrive in Mailpit at <http://localhost:8025>.

`make help` lists all targets.

## Package Map

```text
apps/                 Things that run
  api/                The server: routes, wiring, jobs, Dockerfile, HTTP and Bruno tests
  mcp/                The MCP program for someone's computer
  apk/ ios/ web/      Flutter shells around packages/client
packages/
  core/               Domains, services and ports (no IO)
  contracts/          Request and response shapes, OpenAPI schemas
  database/           PostgreSQL: migrations, repositories, seed, migrate
  middleware/         Sign-in guard, error mapping, limits, CORS, request ids
  notifications/      Email and Web Push
  providers/          AI and exchange rates
  storage/            Receipts in a folder or an S3-compatible bucket
  mcp/                MCP tools, a client of the HTTP API
  logger/             Log setup
  ledger/             Dart: split, balance and recurrence rules
  vault/              RSAuth's encryption for the app: a Rust library behind a Dart function
  client/             Flutter: every screen, the store on the device, sync, assets
spec/vectors.json     Cases that the Rust and the Dart rules both pass
deploy/               Self-hosting with Docker Compose
scripts/              Checks, release, brand and screenshot helpers
docs/                 Product, API, settings, hosting, decisions
```

The root is one Cargo workspace and one Dart workspace. pnpm holds tools only.

## Adding a Feature

1. The entity, its rules and a repository trait in `packages/core/src/domains/<domain>/`, with tests beside them.
2. The SQL in `packages/database/src/repositories/`, and the tables in the baseline migration.
3. Request and response shapes in `packages/contracts/src/`.
4. The routes in `apps/api/src/routes/`, and new services in `apps/api/src/helpers/bootstrap.rs`.
5. [API.md](API.md).
6. An MCP tool in `packages/mcp/src/tools/`, if assistants should have it.
7. Client models and screens in `packages/client/lib/features/<feature>/`: models and repository interfaces in `domain/` (plain Dart), implementations and the repository providers in `data/`, screens and providers in `presentation/`. Layers point one way, `core` <- `features` <- `app`: `core` imports no feature, features never import `app/`, and a feature uses another only through its domain, its `data/providers.dart` and its presentation providers and widgets. A provider that shows ledger data watches `ledgerVersionProvider`. `packages/client/test/architecture_test.dart` enforces the layers; the rules are in the client's [README](../packages/client/README.md#rules).
8. `make check` and `make test-server`.

A check and the write it guards run in one transaction, after taking the lock that the competing write takes too. Anything that changes a group's members or deletes the group locks it first. Anything that books or changes a group expense holds the group first, which other bookings can do at the same time, and then locks the expense. Outside groups, ending a friendship locks the pair and booking an expense holds each pair it checks.

## Testing

| Where | What | Needs |
| --- | --- | --- |
| Beside the code | Rules, parsing, mapping | nothing |
| `packages/core/tests/vectors.rs`, `packages/ledger/test` | `spec/vectors.json` in both languages | nothing, Dart |
| `packages/database/tests/services` | Services on a real database, with a clock the test sets and messages it can read | PostgreSQL |
| `apps/api/tests/http` | The whole server over HTTP: access, limits, paging, MCP, web app | PostgreSQL |
| `apps/api/tests/bruno` | A running server | a server |
| `packages/client/test` | Units, widgets and the client's layers | Flutter |
| `apps/apk/integration_test` | The app on a device or emulator, weekly in CI | Android |
| `scripts/ci/self-host.sh` | The image and `deploy/compose.yml`: start, back up, restore | Docker |

Tests that need PostgreSQL are ignored by `make test` and run by `make test-server`. Each makes and drops its own database on the server in `DATABASE_URL` (`postgres://postgres:postgres@localhost:5432/postgres` when unset).

`make app-e2e` runs `packages/client/test/e2e` against a server it starts with a database of its own. The server part of the Android test needs a running server and its Mailpit (the defines are in the file).

## Dependencies

- Every image is pinned by digest and every workflow action by commit. Dependabot proposes updates after a week.
- `pubspec.lock`, `Cargo.lock` and `pnpm-lock.yaml` are enforced in CI and in the image.
- When you change `.flutter-version`, set `FLUTTER_SHA256` in `apps/api/Dockerfile` to that release's `sha256` from [releases_linux.json](https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json).
- The RSAuth commit is in `Cargo.toml`. Read its changelog before you move it.
