---
name: add-domain
description: Add a new domain end-to-end in this workspace (entity, repository port, service, schema, sqlx repository, contract, API route). Use when adding features, CRUD, or new business domains.
argument-hint: "<DomainName>"
---

# Add Domain

Use the steps that apply to the requested domain. Follow the [layering decision](../../../docs/adr/001-domain-driven-design.md) for `$ARGUMENTS`. `category` is a small domain to copy from.

## Task Progress

```text
- [ ] 1. Entity, port and service in packages/core
- [ ] 2. Tables in the baseline migration, repository in packages/database
- [ ] 3. Shapes in packages/contracts, docs/API.md
- [ ] 4. Routes and wiring in apps/api
- [ ] 5. MCP tool if assistants should have it
- [ ] 6. Tests and checks
```

## Steps

### 1. Core

In `packages/core/src/domains/<name>/`:

- `model.rs`: the entity, its limits as constants, and functions that build and change it and refuse bad input with `DomainError::invalid("<field>", "A sentence for the person.")`. No `serde`, no IO. Take the time as an argument.
- `repository.rs`: an `#[async_trait] pub trait <Name>Repository` with `&mut self` methods. Add it to `Session` in `packages/core/src/ports/store.rs`.
- `service.rs`: `pub struct <Name>Service { runtime: Runtime }`. Each use case opens one `Work` with `self.runtime.begin()`, checks, writes, and calls `work.commit()`. Messages queued on the work go out only after that.
- `mod.rs` re-exports the public types, and `domains/mod.rs` declares the module.

Who may see something is decided here. Something the caller may not see answers `DomainError::not_found`, like something that does not exist. A limit or a check that two requests could race takes a lock first.

### 2. Database

- Change the [baseline migration](../../rules/migrations.md), up and down, and add the tables to `SCHEMA_TABLES` in `packages/database/src/operations/describe/mod.rs`.
- `packages/database/src/repositories/<name>s.rs`: `impl <Name>Repository for SqlxSession`, with bound parameters only. Lists that filter by who may see them do it in SQL, by the same rule as core.

### 3. Contract

Shapes in `packages/contracts/src/<name>s.rs` with `Serialize`, `Deserialize`, `ToSchema` and `#[serde(rename_all = "camelCase")]`, re-exported from `lib.rs`. Lists and details use the [shared envelopes](../api-response-patterns/SKILL.md). Describe the endpoints in [docs/API.md](../../../docs/API.md).

### 4. API

- `apps/api/src/routes/<name>s.rs`: handlers with `#[utoipa::path(...)]` that take a `Caller`, call one service and map the result (`routes/views.rs`). Use `JsonBody`, `PathParams` and `QueryParams`, so bad input gets the shared error body.
- Add the router in `apps/api/src/routes/mod.rs`, to the group whose guards and limits fit.
- Build the service in `apps/api/src/helpers/bootstrap.rs` and add it to `Services`.

### 5. MCP

A tool in `packages/mcp/src/tools/` calls the new endpoint. Quote text that people wrote, and say in its annotations whether it reads, adds, reaches others or deletes. No administration tools ([ADR-004](../../../docs/adr/004-mcp-server.md)).

### 6. Tests

- Rules beside the code in core.
- The service on a real database in `packages/database/tests/services/`, including what outsiders get and what happens when two requests race.
- What only HTTP decides (access tokens, limits, status codes) in `apps/api/tests/http/`.
- `make check` and `make test-server`.
