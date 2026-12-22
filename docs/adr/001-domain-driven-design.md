# ADR-001: Domain-Driven Design and Clean Architecture

## Status

Accepted

## Context

Fairshare has real business rules (split methods, rounding, debt simplification, who may see what) and several ways in: the HTTP API, the MCP server and background jobs. The rules must stay independent of HTTP, PostgreSQL, SMTP and AI vendors, so they can be tested alone and adapters can change.

## Decision

Dependencies point inward. `packages/core` is the centre and does no IO.

```mermaid
flowchart TB
  API[apps/api: routes, jobs, wiring] --> Middleware[packages/middleware]
  API --> Contracts[packages/contracts]
  API --> Database[packages/database]
  API --> Notifications[packages/notifications]
  API --> Providers[packages/providers]
  API --> Storage[packages/storage]
  API --> Mcp[packages/mcp]
  Program[apps/mcp] --> Mcp
  Mcp -. HTTP API .-> API
  Mcp --> Contracts
  Middleware --> Core[packages/core]
  Database --> Core
  Notifications --> Core
  Providers --> Core
  Storage --> Core
```

- **Core** has a folder per domain (`packages/core/src/domains/`) with entities, a repository trait and a service. Services fail with `DomainError` and messages people can read. Domains share one transaction through `Work`, so a rule and the write it guards never come apart.
- **Adapters** implement the traits: SQL in `packages/database`, mail and push in `packages/notifications`, AI and exchange rates in `packages/providers`, receipts in `packages/storage`, accounts from RSAuth in `packages/middleware`. They hold no business rules and do not know each other.
- **`apps/api`** wires everything in one place (`src/helpers/bootstrap.rs`). Handlers translate between contracts and services.
- **`packages/contracts`** has the shapes on the wire. Core does not know them.
- **`packages/ledger`** is the Dart copy of the split and balance rules, for people without a server ([ADR-007](007-local-first.md)). `spec/vectors.json` holds the cases both must pass.

`boundaries.config.mjs` states which crate may depend on what, and `pnpm boundaries` checks it.

## Consequences

### Positive

- Split, balance and access rules are tested without HTTP, and most without a database.
- A new database, mail or AI adapter touches one crate.

### Negative

- Entities, rows and wire shapes are separate types with mappings between them.
- Split and balance rules exist twice.
