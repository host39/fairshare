# CLAUDE.md

Before starting a substantial task, check the current [DotMCP development working agreement](https://github.com/atb00ker/dotmcp/blob/main/development/CLAUDE.md) and its linked rules and skills on the default branch. Follow the guidance relevant to the task alongside the user's latest instructions and this repository's instructions. This file maps those steps to the workspace. When private DotMCP access is unavailable, use the owner's reviewed brief and the repository's own instructions, and report the access limitation.

Fairshare: a self-hosted app for sharing expenses. A Rust (axum) API with an MCP server on PostgreSQL, on clean/DDD layering from the RustInit template, and a Flutter client for Android, iOS and the web that also works without a server. What it is for, what it must do and what is covered is in [docs/product/](docs/product/).

## Workspace

| Area | Local guidance |
| --- | --- |
| Layers and dependencies | [Architecture](.claude/skills/architecture/SKILL.md), [ADR-001](docs/adr/001-domain-driven-design.md) and [boundary checks](boundaries.config.mjs) |
| Domain features | [Add a domain](.claude/skills/add-domain/SKILL.md) in `packages/core`, implement ports in `packages/database` and wire services in `apps/api` |
| HTTP | [API contract](docs/API.md), [response patterns](.claude/skills/api-response-patterns/SKILL.md) and [Bruno tests](.claude/skills/bruno-tests/SKILL.md) |
| Sign-in | [RSAuth integration](.claude/rules/rsauth.md) and [ADR-003](docs/adr/003-authentication.md) |
| Money | [Rules for amounts](.claude/rules/money.md) and [ADR-005](docs/adr/005-money-and-ledger.md) |
| Database and runtime | [SQLx migrations](.claude/rules/migrations.md), [hosting](docs/HOSTING.md) and [environment variables](docs/env.md) |
| Assistants | [MCP](docs/MCP.md) and [ADR-004](docs/adr/004-mcp-server.md) |
| Logs and errors | [Structured logging](.claude/rules/structured-logging.md) and [error messages](.claude/skills/dotted-error-messages/SKILL.md) |
| Client | [Client package](packages/client/README.md), [ledger rules](packages/ledger) and [brand](docs/brand/README.md) |
| Maintenance | [Version files and migration hook](.claude/skills/version-bump/SKILL.md) and [releases](docs/RELEASING.md) |

The [package map](docs/DEV.md#package-map) describes the checkout. Read applicable [path rules](.claude/rules/) for the files you touch. The API uses port 3000 and the web dev server uses 4000.

## Local Checks

Select checks using [DotMCP's verification guidance](https://github.com/atb00ker/dotmcp/blob/main/development/skills/run-checks/SKILL.md) and the repository's [CI path selection](scripts/ci-scope.sh). Run commands from the workspace root.

| Change | Commands |
| --- | --- |
| Markdown, rules or skills | `pnpm check:markdown` and `pnpm exec markdownlint ".claude/**/*.md"` for hidden instructions. Verify changed links and examples. |
| Rust | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo clippy -p fairshare-api --all-targets --no-default-features --features methods -- -D warnings`, `bash scripts/lint-rust-imports.sh`, `cargo test --workspace`, `pnpm boundaries` |
| Database or API behavior | `make test-server` runs everything with PostgreSQL. Each test makes and drops its own database. `make test-bruno` runs requests against a server. |
| Flutter and Dart | `make app-check` (needs Flutter) |
| Split, balance or recurrence rules | Both languages, and new cases in `spec/vectors.json` |
| Image or `deploy/` | `make docker`, then `bash scripts/ci/self-host.sh` (needs Docker). It starts the stack and restores a backup. |
| Dependencies | `make audit` checks advisories, licenses and sources against [`deny.toml`](deny.toml). The Security workflow runs it too. |
| Integrated changes | `make check` formats files, runs lint, tests and boundaries. |

If a check needs something that is not running, say so instead of skipping it silently.

## Fairshare Rules

- Domain rules live in `fairshare-core`, which does no IO. No rules in repositories, handlers or tools.
- Split, balance and recurrence rules exist twice, in `packages/core` and `packages/ledger`. Change both, with cases in `spec/vectors.json`.
- Money is whole minor units. No floats for amounts, in Rust or Dart. Split values are decimal text.
- Objects someone may not see answer like objects that do not exist.
- A check and the write it guards run in one transaction, after taking the lock the competing write takes. The group is locked before the expense.
- Services fail with `DomainError` and messages people can read. The HTTP mapping lives in `fairshare-middleware`. Faults use `DomainError::internal("<dotted.key>", error)`.
- Services are wired in `apps/api/src/helpers/bootstrap.rs` and read from `AppState`.
- `fairshare-mcp` calls the HTTP API, never core or the database, and has no administration tools.
- After changing a contract, change `docs/API.md` too.
- Accounts, sessions, roles and tokens are RSAuth's. Never write sign-in code here.
- Log with `tracing` macros and dotted keys. Never log tokens, codes, invite links, amounts or what people wrote.
- Rust uses `crate::` paths (no `super::` outside test modules).
- No backward compatibility before `1.0.0` ([DotMCP compatibility](https://github.com/atb00ker/dotmcp/blob/main/development/rules/COMPATIBILITY.md)): no shims, fallbacks or old names. The baseline migration may change until then.
- Versions stay as they are until the owner asks for a new one.
- Record every change an operator or user notices under "Unreleased" in [CHANGELOG.md](CHANGELOG.md).
- Release artifacts get no signing, notarization, attestation or store publishing steps beyond what is there.
- The Go server is on the branch `v1`. Never delete that branch or push to it.

## Local Safeguards

- [Claude permissions](.claude/settings.json) govern local commands. `make setup`, `make dev` and `make dev-api` start infrastructure. Setup also migrates and seeds. Starting the server applies migrations. Keep configured database changes and resets under developer control. `make clean` deletes the database volume.
- Husky runs [staged checks](.husky/pre-commit) and the [push guard](.husky/pre-push). Refresh the cached default after a branch change with `git remote set-head origin --auto`. The [local deletion helper](scripts/delete-merged-branch) requires verified ancestry. Follow [DotMCP shipping](https://github.com/atb00ker/dotmcp/blob/main/development/skills/ship-change/SKILL.md) for rebased changes.
