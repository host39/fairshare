# ADR-002: Rust, PostgreSQL and Flutter

## Status

Accepted. Replaces the Go server, which is on the branch `v1`.

## Context

The service is self-hosted, often on a small machine, so the server should be light. The sibling projects run on Rust with one shared template and one sign-in library. Keeping a Go server beside them means a second set of rules, checks and security fixes for the same problems.

## Decision

- **Server: Rust**, laid out like [the shared template](https://github.com/atb00ker/template-rust-init): axum, sqlx, OpenAPI from the code, one static binary.
- **Database: PostgreSQL**, with migrations in the binary. Amounts are `bigint` minor units.
- **Client: Flutter** for Android, iOS and the web. It works, so it stays. The server serves the built web app, so one container is the whole product.
- **Where it leaves the template.** The client is not TypeScript, so the contracts have no TypeScript bindings, and pnpm holds development tools only. There are no Tauri apps.
- **No data moves over.** Nothing is released yet, so the schema starts fresh and nothing reads the Go server's database.

## Consequences

### Positive

- Fixes and checks move between the projects as they are.
- Sign-in is reviewed once, in RSAuth.

### Negative

- Until [#34](https://github.com/host39/fairshare/issues/34) connects it, the client cannot sign in to this server. It works on the device alone.
- Rust builds take longer than Go builds.
