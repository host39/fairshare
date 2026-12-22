# Hosting Your Own Server

> The Rust server in this repository is new, and the apps cannot sign in to it until [#34](https://github.com/host39/fairshare/issues/34) connects them. Until then, use the apps on the device, and the server through its [API](API.md) or [MCP](MCP.md).

## Do You Need a Server?

No. The app works on its own: choose **Use on this device** and everything stays on your phone or in your browser. A server is only needed to use the same data on several devices, share groups with other people, send emails and invites, read receipts with AI, or connect an assistant.

Fairshare has no central service. You, a friend or a club run one server, and everyone who shares expenses connects to it with its address and their email address. There is no password. Whoever runs the server can read the expenses on it ([why](adr/012-end-to-end-encryption.md)).

## With Docker

You need a machine that is always on (1 CPU and 1 GB of memory is plenty), Docker with Compose 2, a domain that points at it, ports 80 and 443 open, and a mailbox that can send over SMTP. The first build downloads Flutter and compiles the server, which takes a while and several gigabytes of disk. A small machine is better off with the image of a [release](https://github.com/host39/fairshare/releases), set as `FAIRSHARE_IMAGE`.

```bash
git clone https://github.com/host39/fairshare && cd fairshare
cp deploy/.env.example deploy/.env    # then fill it in, the file says how
docker compose -f deploy/compose.yml --profile https up -d --build
```

This starts PostgreSQL, the server, [Caddy](https://caddyserver.com) with a certificate for your domain, and the backups. Keep a copy of `deploy/.env` somewhere safe: without `AUTH_ENCRYPTION_KEY` a restored database cannot show people's names.

**Become the administrator.** Sign in with your email address, then enter the `AUTH_SETUP_TOKEN` from `deploy/.env`. Until the apps can do that, with the API:

```bash
server=https://split.example.com
json='Content-Type: application/json'
curl -s $server/api/auth/email/start -H "$json" -d '{"email":"you@example.com"}'
curl -s $server/api/auth/email/verify -H "$json" -d '{"email":"you@example.com","code":"ABCD-EFGH"}'
curl -s $server/api/auth/email/setup -H "$json" -H "Authorization: Bearer <token>" -d '{"setupToken":"..."}'
```

**Behind your own proxy, or on a private network.** Leave out `--profile https`. The server listens on `127.0.0.1:3000` (`PUBLISH_PORT`), and your proxy passes requests on. It should wait at least 200 seconds for an answer, for receipts read by AI. `BASE_URL` has to be `https://`, because sign-in links and the phones' browsers need it. On a VPN, Tailscale can provide the certificate.

**Update.** Pull, then run the same `up -d --build` again. The server applies database changes when it starts. Before 1.0.0 a release may need a new database; [CHANGELOG.md](../CHANGELOG.md) says so.

## Backups

The `backup` service writes to `deploy/backups/` at the start and then once a day: the database (`database-<date>-<time>.dump`) and the receipts (`receipts-<date>-<time>.tar.gz`). A file gets its name only when it is complete. Files older than `BACKUP_KEEP_DAYS` (14) go after a good backup of the same kind, so failing backups never delete the last good one. `docker compose -f deploy/compose.yml logs backup` shows `backup.database.failed` or `backup.receipts.failed`.

They hold every email address and expense and only root can read them. Copy them to another machine regularly, encrypted. They do not include `deploy/.env`.

### Restore

With the names of the files you want:

```bash
compose="docker compose -f deploy/compose.yml"
$compose stop server
$compose exec backup pg_restore --clean --if-exists --exit-on-error \
  -h postgres -U fairshare -d fairshare /backups/database-2026-12-31-0300.dump
$compose run --rm --no-deps --volume fairshare_data:/restore --entrypoint sh backup -c \
  'find /restore -mindepth 1 -delete && tar -xzf /backups/receipts-2026-12-31-0300.tar.gz -C /restore'
$compose up -d
```

Keep the server stopped until both finish without an error. On a new machine, put back `deploy/.env` first and start the stack once, so that the database and the volumes exist.

## When No Administrator Can Sign In

Someone else who has an account can become one:

```bash
docker compose -f deploy/compose.yml exec postgres psql -U fairshare -d fairshare \
  -c "UPDATE auth.users SET role = 'administrator' WHERE email = 'you@example.com'"
```

## On Render

[`render.yaml`](../render.yaml) sets up a free web service and a free database, to [try it out](https://render.com/deploy?repo=https://github.com/host39/fairshare). The file has not been tried with this server yet. Render asks for `BASE_URL`, `AUTH_ENCRYPTION_KEY` and the mail server; the comments in the file say how to make the key. It generates `AUTH_SETUP_TOKEN`, which the dashboard shows. Free services sleep after 15 minutes without a request, and Render deletes the free database after 30 days.

## Push Notifications

Push needs no setup and no Google or Apple account:

- **Web app:** open Account and tap **Enable push notifications**, then allow notifications when the browser asks. The app must be served over HTTPS (or `localhost`). On iPhone and iPad, add the web app to the Home Screen first and enable push from there.
- **Android app:** install a UnifiedPush distributor, for example [ntfy](https://ntfy.sh) from F-Droid or Google Play, and open it once. Then tap **Enable push notifications** in Account and pick the distributor. [Other distributors](https://unifiedpush.org/users/distributors/) work too, including one that relays through Google's push service if you prefer.
- **iPhone app:** not available yet.

The server makes its push key on the first start and keeps it in the database. For an ntfy server on your own network, set `PUSH_ALLOW_PRIVATE=true` ([settings](env.md#push-notifications)).

## Security Checklist

- Serve it over HTTPS. The server then tells browsers to stay on it.
- Make the secrets in `deploy/.env` with the commands in that file. The server refuses the ones from the repository.
- Keep `AUTH_SETUP_TOKEN` to yourself. It stops working once there is an administrator.
- Keep `SIGNUP_MODE=invite` unless you want strangers to ask (`approval`) or join (`open`).
- Behind another proxy, name it in `AUTH_TRUSTED_PROXIES` ([client addresses](env.md#client-addresses)). `deploy/compose.yml` already trusts its own network, so never publish the server's port to other machines: anyone who reaches it directly could pretend to be any address.
- Encrypt the machine's disk, and the copies of the backups.
- Your proxy's access log can hold invite links (`/join/<token>`), which let someone into a group for 14 days. The server's own log leaves the tokens out.
- With AI on, receipt pictures and what people type go to that provider.
- The web app loads nothing from other hosts, except Gravatar pictures for people who opted in.
- The server sends a content security policy that blocks inline scripts. If you change `apps/web/web/index.html`, keep scripts in files.
