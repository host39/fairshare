# Fairshare Server

The HTTP API, sign-in, `/mcp`, the background jobs and, with `WEB_DIR` set, the web app.

| Command | What it does |
| --- | --- |
| `server` | Starts the server |
| `server migrate` | Applies database changes and ends |
| `server health` | Asks the server on this machine whether it is up. Ends with 0 or 1 |

`src/helpers/bootstrap.rs` wires everything, `src/routes/` translates between HTTP and the services, and `tests/http/` tests it all over HTTP. Settings: [docs/env.md](../../docs/env.md). Endpoints: [docs/API.md](../../docs/API.md).
