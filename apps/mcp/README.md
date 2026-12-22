# Fairshare MCP Program

The [MCP tools](../../docs/MCP.md#tools) over standard input and output, for assistants on someone's computer. A server offers the same tools at `/mcp`.

```bash
FAIRSHARE_URL=https://split.example.com FAIRSHARE_TOKEN=rsauth_pat_... cargo run -p fairshare-mcp-stdio
```

The tools are in [`packages/mcp`](../../packages/mcp). This crate holds the settings and the HTTPS client. [docs/MCP.md](../../docs/MCP.md) has the setup for assistants.
