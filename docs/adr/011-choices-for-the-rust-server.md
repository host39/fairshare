# ADR-011: Choices Left Open by the Audit

## Status

Accepted. The owner can overrule any of these before 1.0.0.

## Context

An audit of the Go server in November 2026 left a list of open choices ([#40](https://github.com/host39/fairshare/issues/40)). The rewrite had to pick something for each. The rule was to keep what works, to refuse what could make a balance wrong, and not to add features ([requirements](../product/requirements.md)).

## Decision

### Sharing

| Question | Choice |
| --- | --- |
| Should friendship need a request and an accept? | Not now. Adding someone stays one-sided, as in the Go server. What the answer reveals is bounded instead: it is the same for active and disabled accounts, and 20 new addresses a day is the most anyone can add |
| Can a name-only person be merged into someone's account? | Not now. Giving them an email address links them to whoever later joins with it. When the address already has an account, the request is refused, because moving expenses between people changes balances |
| May an expense change after someone in it left the group? | No. They left settled, and any change could give them a debt they cannot see or pay. Changing, deleting and restoring are all refused. Comments still work |
| May someone who was removed come back through an invite link? | Yes. The person who removed them can revoke the group's links |
| Can people be added to an archived group? | No, by email no more than by link |

### Accounts

| Question | Choice |
| --- | --- |
| Session list, sign out everywhere, token expiry and scopes? | Yes, all from RSAuth ([ADR-003](003-authentication.md)) |
| Do access tokens reach administration? | No |
| Limits shared between servers? | Only those that must survive a restart ([ADR-010](010-hosting.md)) |
| Recovery without an administrator? | In the database ([ADR-008](008-joining-and-administration.md)) |

### Server

| Question | Choice |
| --- | --- |
| Is a CSV export one consistent picture? | It is built in memory before anything is sent, so a failure is an error and never half a file |
| HEIC receipts | Stored and shown, not read by AI. Converting them is work for the app |
| Restart of unhealthy containers | No watcher ([ADR-010](010-hosting.md)) |
| CDN in front | Up to whoever adds one ([ADR-010](010-hosting.md)) |
| Content security policy | The server sends one with the web app it serves: scripts only from the server itself, connections to any HTTPS server because people type in their own server's address, and to HTTP only when `BASE_URL` is HTTP. `blob:` connections let the app read a chosen picture. Someone who serves the web app elsewhere sets their own |

### Client

| Question | Choice |
| --- | --- |
| Where does the web app keep its session? | In the browser's storage, encrypted by the secure storage plugin. The content security policy keeps other scripts away from it |
| Plain `http://` | For addresses on the local network. Anywhere else the app asks first |
| Android backups | On, so data kept on the device alone survives a new phone. The session is not in them |
| Changes made offline | Expenses, payments and new groups wait in the outbox. Everything else needs the server |

### GitHub

Requiring pinned actions and protecting `v*` tags are settings only the owner can change. The workflows already pin every action.

## Consequences

### Positive

- No choice is hidden in the code.

### Negative

- An old expense with a typo stays as it is once someone in it has left.
