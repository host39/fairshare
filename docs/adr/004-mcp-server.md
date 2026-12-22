# ADR-004: MCP Server as an API Client

## Status

Accepted

## Context

Assistants should be able to read balances and add expenses with the same rules as the app. A second path into the domain would duplicate authorization and validation.

## Decision

- `packages/mcp` has the tools. Each calls the HTTP API with the caller's access token, so a tool can do what that token can do and no more. The crate knows the contracts, never core or the database.
- The server offers it at `/mcp` as stateless Streamable HTTP. The calls to the API stay inside the process: they go through the same routes and guards, without a network connection. A request without a token is answered 401 before any MCP work. `MCP_ENABLED=false` removes the endpoint.
- `apps/mcp` is the same server as a program over standard input and output, for assistants on someone's computer. It calls a Fairshare server over HTTPS and follows no redirects, so a token never goes to another host.
- Tools take decimal amounts (`"12.50"`) and answer in readable text with names and ids, which language models handle better than minor units.
- Text that people wrote is quoted, and the instructions tell the assistant to treat it as data. Every tool says whether it reads, adds, reaches other people or deletes, so a host can ask first.
- **There are no administration tools.** The Go server had them behind a switch. An assistant reads text other people wrote, and it should not be possible to talk it into changing who may join. Access tokens cannot reach those routes either.
- A panic in a tool becomes a tool error and does not end the program.

## Consequences

### Positive

- One set of rules for the app, scripts and assistants.

### Negative

- `/mcp` takes access tokens, not OAuth. Clients that only support OAuth cannot connect yet.
