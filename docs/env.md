# Environment Variables

`make setup` copies `apps/api/.env.sample` to `apps/api/.env.local`. The server reads the process environment only: `scripts/with-env.sh <file> <command>` loads a file first (variables already set in the shell win), which is how the `make` targets use `.env.local`. A self-hosted server reads `deploy/.env` ([hosting](HOSTING.md)).

Invalid or missing variables stop the start with a dotted key and every offending name, for example `api.config.env.invalid PORT, BASE_URL`. Switches take `true`/`false`, `on`/`off`, `yes`/`no` or `1`/`0` in any case, and nothing else. A blank value counts as unset.

## Server

| Variable | Default | Description |
| --- | --- | --- |
| `ENVIRONMENT` | required | `local`, `development`, `staging` or `production` |
| `HOST` | `127.0.0.1` | Bind address. The image sets `0.0.0.0` |
| `PORT` | `3000` | HTTP port |
| `BASE_URL` | required outside `local` | Where people reach the server, such as `https://split.example.com`. Links in emails and invites start with it, and sign-ins are made for this address only. It has to be `https`, except on `localhost` |
| `APP_NAME` | `Fairshare` | The name in emails, notifications and the apps |
| `LOG_LEVEL` | `info` | `debug`, `info`, `warn` or `error`. Logs are JSON outside `local` |
| `CORS_ALLOWED_ORIGINS` | none | Comma-separated origins of web apps served elsewhere, each exactly as the browser sends it (`https://app.example.com`, `tauri://localhost`). No wildcards, paths or default ports. `http://localhost` on any port is allowed in `local` |
| `WEB_DIR` | none | Folder with the built web app, which the server then serves. The image sets it |
| `MCP_ENABLED` | `true` | Serve [MCP](MCP.md) at `/mcp` |
| `GRAVATAR` | `true` | Let people opt in to their Gravatar picture. Their friends' apps then load it from gravatar.com, which sees a hash of the email address and who views it |

## Database

| Variable | Default | Description |
| --- | --- | --- |
| `DB_HOST`, `DB_PORT`, `DB_NAME`, `DB_USER`, `DB_PASSWORD` | required | The PostgreSQL connection. Use a direct or session-mode connection, not a transaction-mode pooler |
| `DB_POOL_MAX` | `10` | Connections the server opens at most. Sign-in gets a third of them |
| `DB_SSL` | off in `local`, on elsewhere | On, the certificate must chain to a trusted root and match `DB_HOST` |
| `DB_SSL_ROOT_CERT` | Mozilla roots | PEM file with the CA of the database's certificate |
| `AUTO_MIGRATE` | `true` | Apply pending migrations before listening. `false` only checks that they were applied, with `server migrate` |
| `DB_READONLY_USER`, `DB_READONLY_PASSWORD` | none | Set to `readonly` and a password for `make migrate` or `server migrate` to manage a read-only role. Not for the running server |

## Who May Join

| Variable | Default | Description |
| --- | --- | --- |
| `SIGNUP_MODE` | `invite` | `open`, `invite`, `approval` or `closed` ([what they mean](API.md#administration)). An administrator can change it in the app, which then wins over this variable |
| `SIGNUP_ALLOWED_DOMAINS` | none | Comma-separated domains whose addresses may always join. Single addresses are added in the app |

## Sign-In

[RSAuth](https://github.com/atb00ker/rsauth) handles sign-in and reads the `AUTH_*` variables. These are the ones a server needs or most often changes.

| Variable | Default | Description |
| --- | --- | --- |
| `AUTH_ENCRYPTION_KEY` | required | 32 random bytes in base64url, which encrypt display names in the database: `openssl rand -base64 32 \| tr '+/' '-_' \| tr -d '='`. Without it the names cannot be read again, so back it up |
| `AUTH_EMAIL_SECRET` | required | Keys the stored hashes of sign-in codes: `openssl rand -hex 32` |
| `AUTH_SETUP_TOKEN` | random, logged once | Whoever has it can become the administrator of a new server. At least 16 characters. Useless once there is an administrator |
| `AUTH_METHODS` | `email` | Comma-separated: `email` (a code by email), `password`, `oidc`, `passkey`. The apps offer email only for now |
| `AUTH_PUBLIC_URL` | the origin of `BASE_URL` | The address the apps send their requests to, such as `https://split.example.com`. Set it only when that is not `BASE_URL` |
| `AUTH_TRUSTED_PROXIES` | none | Comma-separated addresses or networks of the reverse proxies in front of the server. See [client addresses](#client-addresses) |
| `AUTH_SESSION_TTL_DAYS` | `30` | A session ends after this many days without use |
| `AUTH_SESSION_MAX_DAYS` | `90` | A session ends after this many days in any case |
| `AUTH_ACCESS_TOKENS` | `true` | Let people make access tokens for scripts and assistants |
| `AUTH_ACCESS_TOKEN_MAX_DAYS` | `365` | The longest an access token can last |
| `AUTH_VAULT` | `true` | Let people turn on [end-to-end encryption](encryption.md). Do not turn it off while an account is encrypted: its devices could no longer sync |
| `AUTH_EMAIL_TTL_MINUTES` | `15` | How long a sign-in code works |
| `AUTH_EMAIL_PER_HOUR` | `5` | Codes per address and hour |
| `AUTH_EMAIL_IP_PER_HOUR` | `30` | Code requests per client address and hour |
| `AUTH_RATE_LIMIT_PER_MINUTE` | `60` | Requests per client address and minute to the routes that need no session |

The [RSAuth integration guide](https://github.com/atb00ker/rsauth/blob/main/docs/integration.md) lists the rest, such as `AUTH_OIDC_*` and `AUTH_MFA`. Values that would let new accounts in around `SIGNUP_MODE` (`open` or `active` for `AUTH_EMAIL_NEW_ACCOUNTS`, `AUTH_REGISTRATION` and `AUTH_OIDC_NEW_ACCOUNTS`) stop the start. So do the secrets of `.env.sample` in `staging` and `production`, and any `AUTH_*` setting that nothing uses, such as `AUTH_OIDC_CLIENT_ID` without the method `oidc`, or a name with a typing mistake.

### Client Addresses

Sign-in, invite previews and `/mcp` are limited per client address. Behind a reverse proxy the connecting address is the proxy's, so name the proxies in `AUTH_TRUSTED_PROXIES`: the server then takes the client from `X-Forwarded-For`, and ignores that header from everyone else. Too few entries put everyone behind the proxy into one shared limit. An entry that covers addresses clients can connect from lets them choose the address that is limited.

| Setup | `AUTH_TRUSTED_PROXIES` |
| --- | --- |
| Reached directly | none |
| [`deploy/compose.yml`](../deploy/compose.yml) | set there, to its own network |
| nginx, Caddy or Traefik on the same machine | `127.0.0.1,::1` |
| Render (`render.yaml`) | `10.0.0.0/8` |
| A CDN in front of one of these | add the CDN's published networks |

## Email

Sign-in codes and notifications use the same mail server. Without one, nobody can sign in by email and notifications go out by push only.

| Variable | Default | Description |
| --- | --- | --- |
| `AUTH_SMTP_URL` | none | `smtps://user:password@host` (TLS from the start) or `smtp://user:password@host:587?tls=required` (STARTTLS). Percent-encode special characters, such as `%40` for `@` |
| `AUTH_SMTP_FROM` | required with a URL | The sender, such as `Fairshare <split@example.com>` |
| `AUTH_SMTP_TIMEOUT_SECONDS` | `10` | For connecting and for each step, 1 to 120 |
| `AUTH_SMTP_ALLOW_PLAIN` | `false` | `local` only: allow a server without TLS, such as Mailpit |
| `AUTH_SMTP_LOG` | `false` | `local` only: log the subject and recipient of each email instead of sending it. It never logs codes, so signing in needs a real or a catching mail server |

| Provider | `AUTH_SMTP_URL` |
| --- | --- |
| Gmail, Google Workspace | `smtp://you%40gmail.com:app-password@smtp.gmail.com:587?tls=required` |
| Outlook, Microsoft 365 | `smtp://you%40example.com:password@smtp.office365.com:587?tls=required` (SMTP AUTH must be on for the mailbox) |
| Fastmail | `smtps://you%40fastmail.com:app-password@smtp.fastmail.com` |
| Amazon SES | `smtp://user:password@email-smtp.<region>.amazonaws.com:587?tls=required` |
| Postmark | `smtp://token:token@smtp.postmarkapp.com:587?tls=required` |
| SendGrid | `smtp://apikey:key@smtp.sendgrid.net:587?tls=required` |

## Receipts

| Variable | Default | Description |
| --- | --- | --- |
| `BLOB_STORE` | `local` | Where receipt images go: `local` (a folder), `postgres` (the database, for hosts without a disk) or `s3` |
| `DATA_DIR` | `data` | The folder for `local`. The image sets `/data` |
| `S3_BUCKET` | required for `s3` | The bucket. Keep it private: the server checks access and serves the images |
| `S3_REGION` | `AWS_REGION` | Its region |
| `S3_ENDPOINT` | AWS | Another S3-compatible service, with its scheme: `https://<account>.r2.cloudflarestorage.com`, `http://minio:9000`. `http` only on a private network |
| `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` | The keys. `AWS_SESSION_TOKEN` is used when set |
| `S3_PREFIX` | none | A prefix for every object name |

## Push Notifications

Push works without any setup: the server speaks Web Push, which reaches browsers through their own push service and Android phones through a [UnifiedPush](https://unifiedpush.org) distributor such as ntfy ([ADR-009](adr/009-push-notifications.md)).

| Variable | Default | Description |
| --- | --- | --- |
| `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY` | generated | The server's key pair in base64url. Set both or neither |
| `VAPID_SUBJECT` | see below | Whom push services contact: a `mailto:` or `https://` URL |
| `PUSH_ALLOW_PRIVATE` | `false` | Allow push services on private addresses, such as ntfy on your home network |

Keys: when `VAPID_PUBLIC_KEY` and `VAPID_PRIVATE_KEY` are empty, the first server to start generates a pair and stores it in the database. Restarts and other instances read the same pair, so nothing needs configuring, and the database backup covers it. Set the variables only to manage the key yourself, for example to keep it across a fresh database. Browsers and distributors bind each subscription to the key, so changing it later silently breaks existing devices: they stop receiving notifications, are removed after repeated failures, and people tap Enable push notifications again. To generate a pair yourself, use any Web Push tool, for example `npx web-push generate-vapid-keys`.

The private key in the database is stored like the rest of your data: it only lets someone send notifications to the devices in the same database, so protect the database as usual.

`VAPID_SUBJECT` defaults to `BASE_URL` when that is `https`, else to the `AUTH_SMTP_FROM` address, else to `admin@` the host of `BASE_URL`.

Outgoing requests: push endpoints come from devices, so the server refuses endpoints that resolve to loopback, private, carrier-grade NAT, link-local, multicast or other reserved addresses, or to a cloud metadata service, and does not follow redirects; IPv6 addresses that carry an IPv4 address (mapped, NAT64, 6to4) are judged by that address. An endpoint whose host is such an address is refused when the device registers. `PUSH_ALLOW_PRIVATE=true` lifts the private, carrier-grade NAT and loopback part; reserved ranges and the metadata services (including AWS's `fd00:ec2::254` and Alibaba Cloud's `100.100.100.200`, which sit inside private ranges) stay blocked. Push requests never go through `HTTPS_PROXY`, because a proxy would make the connection past these checks.

## AI

Fairshare runs no model. With a provider configured, the server sends it what the person typed, the receipt photo when there is one, and the names of their groups and people, and turns the answer into a draft the person checks. Without one, the apps hide the AI buttons.

| Variable | Default | Description |
| --- | --- | --- |
| `AI_PROVIDER` | `none` | `anthropic`, `openai` (any server with an OpenAI-compatible chat API) or `none` |
| `AI_API_KEY` | none | The provider's key. Required for `anthropic` |
| `AI_MODEL` | `claude-opus-5-6` for `anthropic` | The model. Required for `openai`, and it must read images and answer in a JSON schema |
| `AI_BASE_URL` | none | The API root before `/chat/completions`. Required for `openai` |
| `AI_EFFORT` | the model's | `anthropic` only: `low`, `medium`, `high`, `xhigh` or `max` |
| `AI_RATE_LIMIT` | `30` | Scans and drafts per person and hour |
| `RATES_URL` | `https://open.er-api.com/v6/latest/USD` | Daily exchange rates, for receipts in another currency than the group's. Fetched only while AI is on. Takes the open ExchangeRate-API and [Frankfurter](https://frankfurter.dev) formats. `none` turns conversion off |

A scan or draft waits at most three minutes for the provider. A reverse proxy in front of the server should wait at least 200 seconds.

| Provider | `AI_PROVIDER` | `AI_BASE_URL` | `AI_MODEL` (example) |
| --- | --- | --- | --- |
| Anthropic | `anthropic` | empty | empty (defaults to `claude-opus-5-6`) |
| OpenAI | `openai` | `https://api.openai.com/v1` | a vision model of your choice |
| Google Gemini | `openai` | `https://generativelanguage.googleapis.com/v1beta/openai` | a Gemini model of your choice |
| OpenRouter | `openai` | `https://openrouter.ai/api/v1` | any listed vision model |
| Ollama (local) | `openai` | `http://localhost:11434/v1` | a local vision model |
| Your own server | `openai` | its OpenAI-compatible root | its model id |

Receipt photos go to the configured provider. Pick one whose data handling you accept, or run a local model.

## Seed

Read only by `make seed`.

| Variable | Default | Description |
| --- | --- | --- |
| `SEED_DIR` | `packages/database/seed` | Folder with the seed files. `seed` refuses to run in `production` |
| `SEED_SKIP_IF_POPULATED` | none | `1` turns on `SEED_SKIP_QUERY` |
| `SEED_SKIP_QUERY` | none | SQL that returns one boolean. `true` skips the seed |

## MCP Program

Read by [`fairshare-mcp`](../apps/mcp/README.md), not by the server.

| Variable | Default | Description |
| --- | --- | --- |
| `FAIRSHARE_URL` | required | The server's address |
| `FAIRSHARE_TOKEN` | required | An access token |

## Self-Hosted Stack

Read by [`deploy/compose.yml`](../deploy/compose.yml), not by the server.

| Variable | Default | Description |
| --- | --- | --- |
| `DOMAIN` | none | The domain Caddy gets a certificate for, with the profile `https` |
| `PUBLISH_PORT` | `3000` | The port on `127.0.0.1` that reaches the server |
| `FAIRSHARE_IMAGE` | `fairshare:local` | A released image instead of one built from this folder |
| `BACKUP_KEEP_DAYS` | `14` | Days to keep nightly backups |
