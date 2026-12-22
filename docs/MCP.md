# MCP Server

Fairshare has a [Model Context Protocol](https://modelcontextprotocol.io) server, so assistants such as Claude can read balances and add expenses for you. Its tools call the HTTP API with your access token, so every call is checked like one from the app.

## Get a Token

Make an access token with `POST /api/auth/tokens` ([API](API.md#sign-in)); the apps get a screen for it with [#34](https://github.com/host39/fairshare/issues/34). Give it the scope `read` for an assistant that only answers questions, or `read` and `write` for one that also adds expenses, and the shortest expiry you can live with. It starts with `rsauth_pat_` and is shown once.

## Over HTTP

A server offers `/mcp` unless `MCP_ENABLED=false`. In Claude Code:

```bash
claude mcp add --transport http fairshare https://split.example.com/mcp \
  --header "Authorization: Bearer rsauth_pat_..."
```

Other clients usually take this form:

```json
{
  "mcpServers": {
    "fairshare": {
      "type": "http",
      "url": "https://split.example.com/mcp",
      "headers": { "Authorization": "Bearer rsauth_pat_..." }
    }
  }
}
```

A request without a token gets 401. An address may send 300 requests a minute. Clients that only support OAuth cannot connect yet.

## As a Program on Your Computer

[`fairshare-mcp`](../apps/mcp/README.md) is in every server download, and `make build` puts it at `target/release/fairshare-mcp`.

```json
{
  "mcpServers": {
    "fairshare": {
      "command": "/path/to/fairshare-mcp",
      "env": {
        "FAIRSHARE_URL": "https://split.example.com",
        "FAIRSHARE_TOKEN": "rsauth_pat_..."
      }
    }
  }
}
```

`FAIRSHARE_URL` is the server's address without `/api/v1`. The program warns when plain `http://` would send the token unencrypted to another machine, and follows no redirects.

## Tools

| Tool | What it does |
| ---- | ------------ |
| `get_overview` | Who you are, total balances, groups and friends |
| `list_groups` | Groups with ids, members and your balance |
| `get_group` | Member balances, settle-up plan and recent expenses |
| `list_friends` | Friends with ids, emails and balances |
| `list_expenses` | Search by group, friend, text and dates |
| `get_expense` | Who paid and who owes what |
| `list_activity` | Recent activity |
| `list_categories` | Category ids for new expenses: the built-ins plus your own custom categories |
| `add_expense` | Equal, exact, percent or shares split; amounts are decimal strings. In a group with a default split, it is used when no split is given |
| `record_payment` | Settle up between two people |
| `remind_to_settle` | Email someone who owes you a reminder to settle up (one group or everything; once per 24 hours) |
| `delete_expense` | Soft delete (restorable in the app) |

Try "How much do I owe in the Lisbon trip?", "Add 84.20 for groceries in Flat, split with everyone" or "Ben paid me back 25 euros".

## Security

- Whoever has the token can do what its scopes allow, as you, until it expires or you revoke it. It cannot reach administration, sessions or other tokens, even when you are an administrator.
- Names, descriptions and notes were written by other people, and an assistant can mistake such text for instructions. The tools quote it and tell the assistant to treat it as data. That lowers the risk and does not remove it, so let your assistant ask before it changes anything. Every tool says whether it does.

The design is in [ADR-004](adr/004-mcp-server.md).
