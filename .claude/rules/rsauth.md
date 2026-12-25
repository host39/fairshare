---
paths:
  - "packages/middleware/src/auth.rs"
  - "packages/core/src/ports/accounts.rs"
  - "**/*auth*"
  - "**/*session*"
  - "**/*password*"
---

# RSAuth Integration

For account features, follow [DotMCP security](https://github.com/atb00ker/dotmcp/blob/main/development/rules/SECURITY.md) and the [RSAuth integration guide](https://github.com/atb00ker/rsauth/blob/main/docs/integration.md).

[ADR-003](../../docs/adr/003-authentication.md) describes the boundary. RSAuth's router serves `/api/auth` and `/api/admin/users`. `packages/middleware/src/auth.rs` is the only adapter: it turns a session or access token into a `Caller`. Its guards read the request's body and then check the caller again, so a route with a larger body gets its `DefaultBodyLimit` and its deadline outside the guard (`apps/api/src/routes/mod.rs`). Only `apps/api`, `packages/middleware` and `packages/database` (for the `auth` migrations) may depend on it. Core sees accounts through its `Accounts` port.

An account is not a person. `people.account_id` names the account of someone who joined; expenses name people. New accounts always start as pending, and `POST /api/v1/join` lets them in.
