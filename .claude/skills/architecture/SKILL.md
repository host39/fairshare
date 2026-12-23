---
name: architecture
description: DDD layer boundaries and dependency direction for this workspace. Use when adding crates or packages, wiring dependencies across layers, reviewing architecture, or unsure where code belongs (core, an adapter, contracts, middleware or an app).
paths:
  - "packages/**"
  - "apps/**"
---

# Architecture

## When to Use

- Adding or moving code between crates
- Reviewing dependency direction or boundaries
- Unsure whether logic belongs in core, database, contracts, middleware, or an app

Dependencies point inward: adapters depend on the domain, never the reverse. See [docs/adr/001-domain-driven-design.md](../../../docs/adr/001-domain-driven-design.md).

## Layers

| Crate | Contains | Must NOT depend on |
| --- | --- | --- |
| `packages/core` (`fairshare-core`) | Domains, services, ports, `DomainError`, money and split rules | Anything that does IO, contracts, adapters, RSAuth, apps |
| `packages/contracts` (`fairshare-contracts`) | Request and response shapes, OpenAPI schemas | Core, adapters, `axum`, `sqlx`, apps |
| `packages/database` (`fairshare-database`) | PostgreSQL: migrations, repositories, seed | `axum`, contracts, middleware, other adapters, apps |
| `packages/notifications`, `packages/providers`, `packages/storage` | Email and push, AI and rates, receipts | `sqlx`, `axum`, RSAuth, each other, apps |
| `packages/middleware` (`fairshare-middleware`) | Sign-in guard, error mapping, limits, extractors | Database, `sqlx`, apps |
| `packages/mcp` (`fairshare-mcp`) | MCP tools, a client of the HTTP API | Core, database, middleware, `axum` |
| `packages/logger` (`fairshare-logger`) | `tracing` subscriber setup | Database, `sqlx` |
| `apps/api` (`fairshare-api`) | Composition root, routes, jobs, entrypoints | (may use every crate above) |
| `apps/mcp` (`fairshare-mcp-stdio`) | The MCP program for someone's computer | Core, database, middleware |

`packages/ledger` and `packages/client` are Dart. The ledger repeats the split and balance rules of core, and `spec/vectors.json` holds both to the same cases.

`boundaries.config.mjs` encodes these rules; `pnpm boundaries` checks them against `cargo metadata`. Read each rule's `comment` when unsure.

Before you add a dependency to core or a domain crate, read [domain-driven design](https://github.com/atb00ker/dotmcp/blob/main/development/skills/domain-driven-design/SKILL.md). `pnpm boundaries` refuses any crate that is missing from the `only` list of its `approved-only` rule, and the owner approves additions.

## Logging Port

Every crate logs through the `tracing` macros (the facade); only `fairshare-logger` installs a subscriber. Core may use `tracing` but never `tracing-subscriber` or the logger crate.

## Error Handling

```rust
// BAD: build an HTTP response in a handler for a domain failure
return (StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))).into_response();

// GOOD: fail in the service; HttpError maps DomainError to status + body
return Err(DomainError::not_found("Widget", id.to_string()));
```

Infrastructure failures use `DomainError::internal("<dotted.key>", error)` and become `500` with a generic message. HTTP envelopes: `/api-response-patterns`. Log keys: `structured-logging` rule.

## Composition Root

`apps/api/src/helpers/bootstrap.rs` (`ApiContext::create`) parses config, installs the logger, creates the pool, and calls `create_app`. Services and repositories are built there, stored in `AppState`, and read by handlers via `State<AppState>`. Route handlers never construct repositories or pools.

## Verification

```bash
pnpm boundaries
```
