# HTTP API Contract

Fairshare's own endpoints live under `/api/v1`, and sign-in and accounts under `/api/auth` and `/api/admin/users`, which [RSAuth](https://github.com/atb00ker/rsauth/blob/main/docs/reference.md) serves. JSON field names are **camelCase**. The apps, the MCP server and any other client use this contract. A server in `local` also describes it in OpenAPI at `/doc`, with a page to try it at `/ui`.

A JSON request body holds exactly one JSON value of at most 1 MB (16 MB for `POST /import` and `POST /encryption/off`, 8 MB for encrypted records); a larger body answers 413 `PAYLOAD_TOO_LARGE`, and an empty one where a body is required, or anything after the value, 400 `VALIDATION_ERROR`. Fields the server does not know are ignored, so a newer client keeps working against an older server; a misspelled field is therefore ignored too, so clients send field names exactly as documented here.

## Conventions

### Authentication

Send `Authorization: Bearer <token>`. A token is a session from [signing in](#sign-in), or a personal access token (it starts with `rsauth_pat_`) for scripts and assistants. Endpoints that need neither are marked **public**.

An access token has the scopes `read`, `write` or both: `GET` needs `read`, everything else `write` (403 without it). It expires after at most a year. It never reaches the administration routes or push devices, and cannot make, list or revoke tokens: those need a session.

### Money

Amounts are **integers in minor units** of their currency (`1250` in `USD` is `$12.50`, `1250` in `JPY` is `¥1250`). The exponent per currency is published by `GET /config` (`currencies[].exponent`). Clients must never send floats for money.

Balance sign convention, always from the point of view of the caller unless noted: **positive means you are owed**, negative means you owe.

### Currencies

Every group has one currency (`defaultCurrency`), and expenses outside groups use the user's own `defaultCurrency`. The app never asks for a currency per expense: `currency` may be left out of `POST /expenses` and `POST /payments`, and the server fills it in that way. API clients may still send one, and older data can hold several currencies, so balances stay per currency and are never converted. Changing a group's currency affects new expenses only.

When AI reads amounts in another currency (a receipt from abroad), `POST /ai/expense-draft` converts them to the target currency with that day's exchange rate (`RATES_URL`), exactly and line by line: `minor × 10^(exp(to) − exp(from)) × rate(to) / rate(from)`, rounded half away from zero. A warning in the draft says which rate was used and what the receipt total was. If no rate is available the request fails with `RATES_UNAVAILABLE` rather than guessing. `spec/vectors.json` (`conversions`) pins the rule.

### Envelopes

| Kind | Status | Body |
| ---- | ------ | ---- |
| Details | 200/201 | `{ "data": T }` |
| List | 200 | `{ "items": T[], "total": number }` |
| Delete | 204 | empty |
| Error | 4xx/5xx | `{ "error": string, "code": string, "field"?: string, "requestId"?: string }` |

| Code | Status | When |
| ---- | ------ | ---- |
| `VALIDATION_ERROR` | 400 | A value is missing, malformed or not allowed |
| `UNAUTHORIZED` | 401 | No token, or one that is unknown, expired or revoked |
| `FORBIDDEN` | 403 | You can see the object but may not do this |
| `ACCOUNT_PENDING` | 403 | The account waits to be let in, see [Joining](#joining) |
| `ENTITY_NOT_FOUND` | 404 | No such object, or none you may see |
| `NOT_FOUND` | 404 | No such route |
| `METHOD_NOT_ALLOWED` | 405 | The route exists, but not with this method |
| `REQUEST_TIMEOUT` | 408 | The request took too long |
| `CONFLICT` | 409 | The current state does not allow it |
| `ENCRYPTION_ON`, `ENCRYPTION_OFF`, `ENCRYPTION_REQUIRED`, `ENCRYPTION_SHARED`, `ENCRYPTION_KEY_REPLACED` | 422 | See [Encrypted Accounts](#encrypted-accounts) |
| `PAYLOAD_TOO_LARGE` | 413 | The body is too large |
| `UNSUPPORTED_MEDIA_TYPE` | 415 | Not JSON, or not a picture |
| `RATE_LIMITED` | 429 | A limit is used up |
| `INTERNAL_ERROR` | 500 | A fault in the server |
| `AI_DISABLED`, `RATES_UNAVAILABLE`, `ENCRYPTION_UNAVAILABLE` | 503 | AI is not set up, no exchange rate is available, or the server runs with `AUTH_VAULT=false` |

`field` is the path to the offending value in the request body: a field name, or an indexed path such as `splits[1].userId` when the server can tell which entry is wrong (some rules still name the whole list, such as `splits`). Several codes share a status, so clients read `code`, never the status alone; a 502, 503 or 504 without the error envelope comes from a proxy in front of the server, not from the server. The routes of RSAuth use the same envelope with [their own codes](https://github.com/atb00ker/rsauth/blob/main/docs/reference.md).

Every response carries an `X-Request-Id` header, the same id as `requestId` in an error body and in the server log. A client may send its own `X-Request-Id` of 1 to 64 letters, digits, `.`, `_` or `-`; any other value is replaced by one the server makes. The server log records each request's method and path, with the invite token in `/join/{token}` and `/invites/{token}` replaced by `{token}`.

An object the caller may not see answers 404 `ENTITY_NOT_FOUND`, exactly as an id that does not exist, so ids of other people's groups, expenses, comments, categories and people reveal nothing. 403 `FORBIDDEN` is only for objects the caller can see but may not change.

Every list accepts `limit` (max 200) and `offset` (default 0), and `total` counts the whole list. `GET /expenses`, `GET /activity` and `GET /admin/requests` return 50 items when `limit` is left out. The other lists then return everything. Limits keep the largest of them in check: a person belongs to at most 1000 groups (archived ones included), an expense holds at most 500 comments and a group at most 20 usable invite links.

Dates are `YYYY-MM-DD`; timestamps are RFC 3339 UTC.

## Shared Shapes

```jsonc
// User (email is null for people added by name only)
{ "id": "uuid", "email": "a@b.c" | null, "name": "Ada", "defaultCurrency": "USD",
  "avatarColor": "#7C4DFF", "avatarUrl": "https://gravatar.com/avatar/<sha256>?s=160&d=404" | null,
  "status": "active" | "invited" | "placeholder" }
// avatarUrl is set only when the person turned on Gravatar (and the host allows it).
// It answers 404 when they have no Gravatar, so clients keep the initials as a fallback.
// An account an administrator disabled still shows as "active", so nobody else learns of it.

// Me (User plus private settings). In notifications the top-level switches
// are for email; push has the same keys.
{ ...User, "timezone": "Europe/Berlin", "gravatar": false, "role": "user" | "manager" | "administrator",
  "notifications": { "expenseAdded": true, "expenseUpdated": true, "paymentReceived": true, "addedToGroup": true,
                     "reminders": true, "approvals": true,
                     "push": { "expenseAdded": true, "expenseUpdated": true, "paymentReceived": true, "addedToGroup": true, "reminders": true,
                               "approvals": true } } }

// PushSubscription (one of your devices; the endpoint is only shown to you)
{ "id": "uuid", "platform": "web" | "unifiedpush", "label": "Firefox on Linux",
  "endpoint": "https://push.example.com/...", "createdAt": "RFC3339", "lastSuccessAt": "RFC3339" | null, "failures": 0 }

// Balance (one per currency, only non-zero entries are returned)
{ "currency": "EUR", "amount": 1250 }

// Debt (an edge of the settle-up graph)
{ "from": "uuid", "to": "uuid", "currency": "EUR", "amount": 1250 }

// Group
{ "id": "uuid", "name": "Lisbon trip", "kind": "home" | "trip" | "couple" | "other",
  "defaultCurrency": "EUR", "simplifyDebts": true, "emoji": "✈️", "color": "#00BFA5",
  "archived": false, "createdAt": "...", "updatedAt": "...",
  "members": [User], "balances": [Balance] /* caller's balance in this group */,
  "defaultSplit": DefaultSplit | null }

// DefaultSplit (see "Default Split" below); values are decimal strings
{ "method": "equal" | "percent" | "shares", "values": { "<userId>": "60" } }

// Category (GET /categories; GET /config lists built-ins without custom and mine)
{ "id": "food.dining" | "custom.<uuid>", "name": "Dining out", "group": "Food and drink",
  "icon": "restaurant", "custom": false, "mine": false }

// Expense (payments are expenses with kind = "payment")
{ "id": "uuid", "groupId": "uuid" | null, "kind": "expense" | "payment",
  "description": "Dinner", "category": "food.dining", "currency": "EUR",
  "total": 9000, "date": "2026-11-20", "notes": "",
  "splitMethod": "equal" | "exact" | "percent" | "shares" | "adjustment" | "itemized",
  "shares": [{ "userId": "uuid", "paid": 9000, "owed": 3000, "value": null | "33.33" }],
  "items": [{ "name": "Pizza", "amount": 2400, "userIds": ["uuid"] }],   // itemized only
  "tax": 0, "tip": 0,                                                    // itemized only
  "receiptId": "uuid" | null, "recurrence": "none" | "weekly" | "biweekly" | "monthly" | "yearly",
  "nextDate": "2026-12-20" | null /* recurring only: the date the next copy is booked */,
  "createdBy": "uuid", "updatedBy": "uuid", "createdAt": "...", "updatedAt": "...",
  "deleted": false, "commentCount": 2,
  "myBalance": -3000 /* caller's paid - owed in this expense */ }

// Activity
{ "id": "uuid", "kind": "expense.created" | "expense.updated" | "expense.deleted" | "expense.restored"
  | "expense.stopped" | "payment.created" | "comment.created" | "group.created" | "group.updated" | "group.deleted" | "group.member-added"
  | "group.member-removed" | "group.member-joined" | "friend.added" | "reminder.sent",
  "actor": User, "groupId": "uuid" | null, "expenseId": "uuid" | null,
  "summary": "Ada added “Dinner” in Lisbon trip", "data": { ... }, "createdAt": "..." }
```

### Split Input

`POST /expenses` and `PUT /expenses/{id}` take `payers` and `splits`. The server computes every `owed` amount; rounding remainders are spread one minor unit at a time, deterministically.

| `splitMethod` | `splits[].value` | Rule |
| ------------- | ---------------- | ---- |
| `equal` | omitted | Total split evenly between listed users |
| `exact` | minor units | Values must sum to `total` |
| `percent` | percentage, up to 4 decimals | Values must sum to `100` |
| `shares` | positive number | Proportional to shares |
| `adjustment` | minor units (may be negative) | Each user owes the adjustment, the rest is split evenly |
| `itemized` | omitted | `items[].userIds` share each item evenly; `tax` and `tip` are spread proportionally to each user's item subtotal; `total` must equal items + tax + tip |

Split values are plain decimals such as `60`, `-3.5`, `1.` or `.25`: at most 20 characters and four decimal places, without exponents, fractions, base prefixes or digit separators. Surrounding whitespace is trimmed, and the trimmed value is what the expense stores. `splits[].value` is always a string, never a JSON number; responses (`shares[].value`, draft `splits[].value`) always give it as a string in plain form, `.5` as `"0.5"` and `1.` as `"1"`, so clients never need to read it as a float.

`payers` is a list of `{ "userId", "amount" }` whose amounts sum to `total`. Every user in `payers`, `splits` or `items` must be a group member (group expense) or the caller's friend (non-group expense). Any current member may book a group expense, even one they are not part of; outside groups the caller must be one of the people in it. Outside groups, everyone who ends up owing money must also be connected (friends, or members of a common group) with everyone who ends up getting money back, since the expense leaves those pairs owing each other; otherwise 400 on `splits`. A recurring expense outside groups stops repeating once that no longer holds.

An expense lists at most 200 payers and 200 people in `splits`; an itemized expense has at most 200 items with at most 200 people each (400 on `payers`, `splits` or `items` otherwise).

`date` runs from `2000-01-01` up to one year after today (400 on `date` otherwise); an update that leaves it out keeps the expense's date.

A recurring expense repeats on its `recurrence`: a background job books each occurrence as a new expense, and the schedule moves to the newest copy, so editing the latest expense edits the series. Monthly and yearly series keep the day of the month they started on; in a shorter month they fall on its last day and return to their day afterwards (a series from 31 January books 28 February, then 31 March). Changing the date of the latest expense moves the series to the new day. When a series has fallen behind, only the 12 most recent missed occurrences are booked and older ones are skipped. A series ends instead of repeating once someone in it has left the group (or, outside groups, is no longer connected to the person who created it); that is recorded as `expense.stopped`.

An expense's `updatedAt` is its version: RFC 3339 UTC with fractional seconds (up to microseconds), so two edits within the same second have different versions. An update may send `updatedAt`: the `updatedAt` of the expense as the client last saw it, unchanged. When the expense has been changed (or deleted) since, the update is refused with 409 `CONFLICT` and nothing is saved, so one person's edit never silently replaces another's; reload the expense and edit again. An update that would leave the changed expense exactly as it is (the same edit sent again, for example by a client replaying it after a lost answer) is not refused: it answers 200 with the expense unchanged and saves nothing. Without `updatedAt` the update always replaces the current version. Updating a deleted expense is a 409 either way.

`category` is a built-in id other than `payment`, or a custom category id (`custom.<uuid>`). A custom id must be one of the caller's own live categories; an update may also keep the category the expense already has, even when it belongs to another member or was deleted.

### Default Split

A group can store the split that new expenses in it start with. Clients apply it when someone adds an expense (the user can still change it), and AI drafts in the group start with it unless the instructions name who takes part; it never changes saved expenses. Only methods that do not depend on the total can be defaults.

| `method` | `values` | Rule |
| -------- | -------- | ---- |
| `equal` | `{}` | Everyone in the group, equally |
| `percent` | every current member, `"0"` leaves someone out | Plain decimals (at most four decimal places), never negative, adding up to exactly `100` |
| `shares` | every current member, `"0"` leaves someone out | Plain decimals (at most four decimal places), never negative, adding up to more than zero |

A `percent` or `shares` default applies only while its members are exactly the group's members. When someone joins or leaves, `Group.defaultSplit` is `null` (the default is treated as absent) until the group's members match it again or someone saves a new one, so a stale default never silently produces a wrong split. Violations return 400 with `field: "defaultSplit"`. The same rules run on the device (`packages/ledger`) and are tested with `spec/vectors.json`.

## Endpoints

### System

| Method | Path | Notes |
| ------ | ---- | ----- |
| GET | `/health` | **public**, outside `/api/v1`: `{ "status": "healthy" }` while the server runs |
| GET | `/health/ready` | **public**, outside `/api/v1`: also checks the database, `{ "status", "database" }`, 503 when it is down |
| GET | `/config` | **public**: `{ data: { appName, aiEnabled, signupMode: "open" \| "invite" \| "approval" \| "closed", currencies: [{ code, name, symbol, exponent }], categories: [{ id, name, group, icon }], pushEnabled, vapidPublicKey, gravatarEnabled } }`. `vapidPublicKey` is what a browser subscribes with, and missing while push is off |

### Sign-In

These routes are outside `/api/v1` and served by RSAuth, whose [reference](https://github.com/atb00ker/rsauth/blob/main/docs/reference.md) has every field.

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/api/auth/setup` | | **public**: whether the server still needs its first administrator (`needsSetup`), and the sign-in `methods` |
| POST | `/api/auth/email/start` | `{ email }` | **public**, 202 with `expiresInSecs`. The answer is the same for every address. The email has a code such as `ABCD-EFGH` and a link to `BASE_URL/sign-in#token=<token>` |
| POST | `/api/auth/email/verify` | `{ email, code }` or `{ token }` | **public**: a session. A new account starts as pending: call `POST /api/v1/join` next |
| POST | `/api/auth/email/setup` | `{ setupToken }` | Makes the signed-in account the first administrator. Refused once there is one |
| GET | `/api/auth/me` | | The account: its email, role and whether it is pending |
| POST | `/api/auth/logout` | | Ends this session, and removes the push devices it registered |
| GET | `/api/auth/sessions` | | Your sessions |
| DELETE | `/api/auth/sessions/{id}` | | Ends one |
| POST | `/api/auth/sessions/revoke-others` | | Ends all but this one |
| GET | `/api/auth/tokens` | | Your access tokens, without the secret |
| POST | `/api/auth/tokens` | `{ name, scopes: ["read", "write"], expiresInDays }` | An access token, shown once. Needs a recent sign-in |
| DELETE | `/api/auth/tokens/{id}` | | Revokes one |

### Joining

Signing in proves an email address. Whether that person may use the server is a second step, which [the sign-up mode](#administration) decides. Until then every route under `/api/v1` except `/config`, `/join` and the invite preview answers 403 `ACCOUNT_PENDING`.

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| POST | `/join` | `{ invite? }` | `{ data: { status: "joined" \| "waiting" \| "declined", me?: Me } }`. `invite` is the token of a group invite link. Calling it again is fine and tells how the request stands |

`waiting` means that an administrator or manager has to approve the person; they get an email when that happened. When the mode refuses the person outright, the answer is 403 and the pending account is removed. Someone who then gets an invite link signs in again and sends its token with the first `/join`.

### Me

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/me` | | `{ data: Me }` |
| PATCH | `/me` | `{ name?, defaultCurrency?, timezone?, avatarColor?, gravatar?, notifications? }` | `{ data: Me }`. In `notifications`, an omitted `reminders` keeps its current value. `gravatar: true` needs an email and `gravatarEnabled` on the server |
| GET | `/me/balances` | | `{ data: { balances: [Balance], owed: [Balance], owing: [Balance] } }` totals across everything |
| GET | `/me/push-subscriptions` | | List of PushSubscription, newest first |
| POST | `/me/push-subscriptions` | `{ endpoint, keys: { p256dh, auth }, platform?: "web" \| "unifiedpush", label? }` | 201 `{ data: PushSubscription }`, or 200 when the endpoint was already registered (refreshed) |
| DELETE | `/me/push-subscriptions/{subscriptionId}` | | 204 |
| POST | `/me/push-subscriptions/test` | | `{ data: { sent, failed, removed } }` after sending a test notification to every device of the caller |

Notification preferences: `PATCH /me` with `notifications` merges, so omitted keys keep their value. `{ "notifications": { "push": { "paymentReceived": false } } }` turns off push for payments and leaves everything else as it was. Unknown kinds added later default to on. `approvals` is about people waiting to join, which only administrators and managers are told about (see Administration).

Push subscriptions follow the Web Push standards: the body of `POST /me/push-subscriptions` is what `PushSubscription.toJSON()` returns in a browser (plus `platform` and `label`), and UnifiedPush on Android provides the same endpoint and keys. Rules: the endpoint must be an `https` URL (any port), and a URL whose host is an IP address the server would refuse to contact (see `PUSH_ALLOW_PRIVATE` in [env.md](env.md#push-notifications)) is rejected with 400; `p256dh` is an uncompressed P-256 public key and `auth` 16 bytes, both base64url. Registering is idempotent on the endpoint: the existing row is refreshed (its failure count is reset only when the keys changed), and it moves to the caller if another account registered it (the device now belongs to whoever is signed in). A device belongs to the session that registered it (or last refreshed it): signing out or the session expiring removes the device, so it stops getting the account's notifications. At most 25 devices per user, counting a device moved from another account (409 beyond that). `POST .../test` returns 409 when push is off or no device is registered, and waits at most 15 seconds. Each account may register devices 20 times a minute and send 5 test notifications a minute (429 `RATE_LIMITED`). When push is off on the server, `POST` returns 409.

Delivery: the server encrypts each message (RFC 8291, `aes128gcm`) and signs it with VAPID (RFC 8292), with a TTL of one day. The decrypted payload is small JSON, `{ "title": "Ada added “Rent”", "body": "Ada added “Rent” (€1,000.00) in Flat. Your share: €500.00.", "url": "<BASE_URL>" }`, with the same text as the email. A device the push service answers 404 or 410 for is removed; other failures, including no answer within 5 seconds, are counted (`failures`) and a device is removed after 25 failures in a row. Push is sent in the background, to all devices of a person at once.

### Friends

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/friends` | | List of `{ user: User, balances: [Balance] }` (positive: friend owes you) |
| POST | `/friends` | `{ email?, name? }` | 201 `{ data: { user, balances } }`; with an email, creates an invited user when new and emails an invite; with only a name, creates a `placeholder` person |
| PATCH | `/friends/{userId}` | `{ email }` | `{ data: { user, balances } }`; gives a placeholder you created an email and invites them. 404 for anyone you did not add by name; 409 when the email already has an account (what was recorded for the placeholder cannot be moved to an existing account) or the person already has an email |
| GET | `/friends/{userId}` | | `{ data: { user, balances, groups: [{ groupId, groupName, balances }], nonGroup: [Balance] } }` |
| DELETE | `/friends/{userId}` | | 204; 409 when balances are not settled, or when you are connected only through a group you share (leave the group instead) |

Adding people sends email, so it is limited. `POST /friends`, `PATCH /friends/{userId}`, `POST /groups`, `POST /groups/{groupId}/members` and `POST /reminders` share a budget of 20 requests a minute per account (429 `RATE_LIMITED`). Each account may invite 20 new email addresses a day, counting every address that gets an invitation from these routes; a request that would go over answers 429 `RATE_LIMITED` and adds nobody. The invitation email is sent once the request has succeeded. Someone added to groups by the same person is emailed about it at most 3 times a day; later additions still reach their devices.

Each account may have up to 1000 people it added by name only (placeholders, from `/friends`, `/groups` and `/import`); adding another answers 409 `CONFLICT`. Giving a placeholder an email frees its place.

### Groups

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/groups` | `?archived=true&limit=&offset=` | List of `Group`, most recently changed first |
| POST | `/groups` | `{ id?, name, kind?, defaultCurrency?, simplifyDebts?, emoji?, color?, defaultSplit?, members?: [{ email?, name? }] }` | 201 `{ data: Group }` (a member with a name and no email is added as a placeholder); `defaultSplit` is checked against the members after they are added. 409 when the caller or someone added is already in 1000 groups |
| GET | `/groups/{groupId}` | | `{ data: Group }` |
| PATCH | `/groups/{groupId}` | `{ name?, kind?, defaultCurrency?, simplifyDebts?, emoji?, color?, archived?, defaultSplit? }` | `{ data: Group }`; `defaultSplit: null` clears it, leaving it out keeps it |
| DELETE | `/groups/{groupId}` | | 204; 403 when the caller may not delete it; 409 when not settled |
| POST | `/groups/{groupId}/members` | `{ email?, name? }` | 201 `{ data: Group }` (name only adds a placeholder); 409 when that person is already in 1000 groups |
| DELETE | `/groups/{groupId}/members/{userId}` | | 204; 409 when that member is not settled. A member may remove themselves (leave). 409 when nobody who can sign in would be left (only people added by name remain): delete the group instead |
| GET | `/groups/{groupId}/balances` | | `{ data: { members: [{ userId, balances: [Balance] }], debts: [Debt] } }` (debts are simplified when `simplifyDebts` is on) |
| GET | `/groups/{groupId}/export` | | `text/csv` of all expenses and payments, oldest first. Columns: `Date,Description,Category,Kind,Currency,Cost`, then one per member (by name) and one per former member still in an expense (by name, then id), holding that person's net (paid minus owed). Amounts are decimals such as `90.00`; text that starts with `= + - @`, a tab or CR is prefixed with `'`. If the export fails once the file has started, the connection is closed before the file ends, so a download that completes is always whole. On-device mode writes the same file |
| POST | `/groups/{groupId}/invites` | | 201 `{ data: Invite }` with `token` and `url` (shown once). 409 for archived groups, and when the group already has 20 usable links (revoke one first) |
| GET | `/groups/{groupId}/invites` | | List of usable `Invite` (unexpired, created by a current member), without `token` and `url` |
| DELETE | `/groups/{groupId}/invites/{inviteId}` | | 204; the link stops working |

Deleting a group removes it for everyone, with all its expenses, payments, comments and activity. Only the person who created the group may delete it; once the creator is no longer a member, any member may. The group must be settled. The deletion is recorded as `group.deleted` (with `groupId: null` and the name in `data.groupName`) in the feed of everyone who was still a member, so it outlives the group.

A group has at most 100 members, its creator included. `POST /groups` with more `members` and `POST /groups/{groupId}/members` on a full group answer 400 `VALIDATION_ERROR` on `members`; joining a full group through an invite link answers 409 `CONFLICT`.

### Invite Links

Any group member can create a link that lets anyone who has it join the group. Links last 14 days and can be used many times until they expire or are revoked. A link stops working once the person who created it leaves or is removed from the group, so removing someone also ends the links they shared. The token is 32 random bytes in base64url; the server stores only its SHA-256 hash. `url` is `BASE_URL/join/<token>`, which opens the web app (QR codes encode it).

```jsonc
// Invite
{ "id": "uuid", "token": "base64url" /* create only */, "url": "https://split.example.com/join/<token>" /* create only */,
  "createdBy": "uuid", "expiresAt": "...", "createdAt": "..." }

// InvitePreview
{ "groupName": "Flat", "emoji": "🏠", "color": "#00897B", "memberCount": 3, "invitedBy": "Ada" }
```

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/invites/{token}` | | **public**, rate limited per IP: `{ data: InvitePreview }`. 404 for unknown, revoked and expired tokens, links whose creator has left the group or was disabled, and links to archived groups, alike |
| POST | `/invites/{token}/accept` | | `{ data: Group }`; adds the caller to the group and records `group.member-joined`. Accepting again, or as a member, returns the group unchanged. 409 when the caller is already in 1000 groups |

People without an account follow the link, sign in, call `POST /join` with the token, then accept.

### Expenses and Payments

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/expenses` | `?groupId=&friendId=&q=&category=&from=&to=&kind=&includeDeleted=` | List of `Expense`, newest `date` first |
| POST | `/expenses` | `{ id?, groupId?, description, currency?, total, date?, category?, notes?, splitMethod, payers, splits?, items?, tax?, tip?, receiptId?, recurrence? }` | 201 `{ data: Expense }`. `date` defaults to today in UTC |
| GET | `/expenses/{expenseId}` | | `{ data: Expense }` |
| PUT | `/expenses/{expenseId}` | same as POST (full replace), plus `updatedAt?` | `{ data: Expense }`; 409 when someone in it has left the group, or when `updatedAt` is set and the expense has changed since, unless the update would change nothing |
| DELETE | `/expenses/{expenseId}` | | 204 (soft delete); 409 when someone in it has left the group |
| POST | `/expenses/{expenseId}/restore` | | `{ data: Expense }`; 409 when someone in it has left the group |
| GET | `/expenses/{expenseId}/comments` | `?limit=&offset=` | List of `{ id, expenseId, user: User, body, createdAt }`, oldest first |
| POST | `/expenses/{expenseId}/comments` | `{ body }` | 201 `{ data: Comment }`; 409 when the expense already has 500 comments |
| DELETE | `/comments/{commentId}` | | 204 (author only; 403 for someone else's comment you can see, 404 when you cannot see the expense) |
| POST | `/payments` | `{ id?, groupId?, fromUserId, toUserId, amount, currency?, date?, notes? }` | 201 `{ data: Expense }` (kind `payment`) |

A payment is always one person paying another. `PUT /expenses/{id}` on a payment takes the usual expense body but must keep that shape: one entry in `payers` paying the whole `total` and one other person in `splits` (400 otherwise). Only the people, `total`, `currency`, `date` and `notes` are used; the description stays `Payment`, the category `payment`, and payments never recur. Only payments use the `payment` category.

Someone who has left a group still sees the group's expenses and payments they were part of, with their comments, but only current members may edit, delete, restore or comment on a group's expenses (404 otherwise). Outside groups, everyone in an expense may.

`POST /expenses`, `PUT /expenses/{expenseId}` and `POST /payments` share a budget of 300 requests a minute per account (429 `RATE_LIMITED`), far above what a person or the app replaying its offline queue sends; a queue that reaches it waits and carries on. `POST /import` books its expenses without counting against it.

People leave a group only once they are settled, so a group expense or payment that includes someone who has left can no longer be changed, deleted or restored (409 `CONFLICT`): that could give them a balance in a group they can no longer act in.

### Reminders

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| POST | `/reminders` | `{ userId, groupId? }` | 201 `{ data: { id, userId, groupId, balances: [Balance], emailed, sentAt } }` |

Asks someone who owes you money to settle up: in one group when `groupId` is set, otherwise across everything you share. `balances` is what they owe you (positive amounts only, per currency). The reminder is emailed unless they turned the `reminders` notification off (`emailed: false`), and recorded as `reminder.sent` in both people's activity. Errors: 409 `CONFLICT` when they owe you nothing in that scope, or have no email address (people added by name only); 429 `RATE_LIMITED` when you already reminded them in the same scope in the last 24 hours, or sent them 3 reminders across all scopes in that time (enforced in the database); 400 when `groupId` is not one of your groups.

### Categories

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/categories` | | List of `Category`: the built-ins, then the caller's own custom categories and custom categories used by expenses the caller can see (`mine: false`), by name |
| POST | `/categories` | `{ id?, name, icon?, group? }` | 201 `{ data: Category }`; repeating a create with the same `id` returns the existing category; repeating it after you deleted the category brings it back with the details sent; an `id` owned by someone else returns 409 |
| PATCH | `/categories/{categoryId}` | `{ name?, icon?, group? }` | `{ data: Category }`; owner only (404 otherwise) |
| DELETE | `/categories/{categoryId}` | | 204; owner only |

Rules: `name` is 1 to 40 characters (whitespace collapsed). `icon` is one of `restaurant`, `local_grocery_store`, `local_bar`, `local_cafe`, `home`, `bolt`, `wifi`, `cleaning_services`, `chair`, `build`, `pets`, `local_gas_station`, `local_parking`, `local_taxi`, `directions_bus`, `directions_car`, `flight`, `hotel`, `attractions`, `movie`, `sports_esports`, `music_note`, `sports_soccer`, `subscriptions`, `checkroom`, `redeem`, `medical_services`, `school`, `child_care`, `shield`, `account_balance`, `shopping_bag`, `receipt_long`, `label`, `star`, `favorite`, `work`, `fitness_center`, `park`, `celebration`, `cake`, `savings`, `devices`, `menu_book`, `palette`, `volunteer_activism`, `local_laundry_service`, `content_cut` (default `label`). `group` is the display group, one of the built-in groups (`Food and drink`, `Home`, `Transportation`, `Travel`, `Entertainment`, `Life`, `Other`; default `Other`). Client-chosen ids look like `custom.<uuid>` (lowercase). Each person keeps up to 200 categories.

Deleting hides a category from listings and from new expenses but never rewrites history: expenses keep its id, clients show them as General, and `/stats` counts them under `general`. `GET /config` keeps returning only the built-ins.

### Activity and Stats

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| GET | `/activity` | `?groupId=&expenseId=` | List of `Activity`, newest first |
| GET | `/stats` | `?groupId=&from=&to=&currency=` | `{ data: { currency, totalSpent, byCategory: [{ category, name, amount }], byMonth: [{ month: "2026-11", amount }], byMember: [{ userId, paid, owed }] } }`. `totalSpent` is your share (or the group total when `groupId` is set). Custom categories are grouped by id with their names; deleted ones count as `general` |

### Receipts and AI

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| POST | `/receipts` | `multipart/form-data` field `file` (jpeg, png, webp, heic; max 10 MB; AI reads jpeg, png and webp only) | 201 `{ data: { id, contentType, size, createdAt } }`; 409 `CONFLICT` when you already hold 50 receipts, or 200 MB, that no expense uses; 429 `RATE_LIMITED` after 60 uploads in an hour |
| GET | `/receipts/{receiptId}` | | the image bytes |
| POST | `/receipts/{receiptId}/scan` | `{ currency? }` (ISO 4217 code used when the receipt shows none) | `{ data: ReceiptScan }`; 400 `VALIDATION_ERROR` on `currency` for an unknown code, or on `file` for a HEIC receipt; 503 `AI_DISABLED` when the host did not configure AI |
| POST | `/ai/expense-draft` | `{ text?, groupId?, receiptId? }` | `{ data: ExpenseDraft }` in the group's (or your) currency, converted when the receipt is in another one; 400 `VALIDATION_ERROR` on `file` for a HEIC receipt; 503 `AI_DISABLED` when the host did not configure AI, 503 `RATES_UNAVAILABLE` when a conversion is needed but no rate is available |

A receipt that no expense uses (deleted expenses count, since they can be restored) is removed by the cleanup job a day after its upload, image and all; attach it to an expense before then.

Anyone who can see an expense can read its receipt, but only the person who uploaded a receipt may put it on an expense (`receiptId`); otherwise the request answers 400 `VALIDATION_ERROR` on `receiptId`. Editing an expense that already has someone else's receipt keeps it.

Every AI request is billed to the host, so `POST /receipts/{receiptId}/scan` and `POST /ai/expense-draft` share a budget per account of `AI_RATE_LIMIT` requests an hour (30 unless the host changed it), and one server runs at most 8 of them at once. Beyond either limit the request answers 429 `RATE_LIMITED` without reaching the provider.

```jsonc
// ReceiptScan
{ "merchant": "Cafe Lua", "date": "2026-11-20" | null, "currency": "EUR",
  "items": [{ "name": "Pizza", "quantity": 1, "amount": 1200 }],
  "subtotal": 4000, "tax": 320, "tip": 400, "total": 4720, "category": "food.dining" }

// ExpenseDraft: a ready-to-review POST /expenses body (never saved automatically)
{ "groupId": "uuid" | null, "receiptId": "uuid" | null, "description": "Dinner", "currency": "EUR",
  "total": 5000, "date": "2026-11-24", "category": "food.dining",
  "splitMethod": "equal" | "percent" | "shares" | "itemized",
  "payers": [{ "userId": "uuid", "amount": 5000 }],
  "splits": [{ "userId": "uuid", "value"?: "60" }],                    // value only for a percent or shares default
  "items": [{ "name": "Pasta", "amount": 2000, "userIds": ["uuid"] }],  // itemized drafts
  "tax": 400, "tip": 0,
  "warnings": ["Could not match “Sam” to anyone you know."] }
```

**How drafts work.** Fairshare runs no model itself. The server sends the user's instructions (for example "Ben had the pasta, split the rest with everyone in Lisbon trip"), the receipt photo when `receiptId` is given, and a system prompt to the provider the host configured (see [env.md](env.md#ai)). The system prompt lists today's date, the user's own name, the people they can split with (each by id and display name only, numbered when two share a name; no email addresses or other details), their groups with ids, members and currencies, the categories, and the rules for filling the answer; the provider must answer in a fixed JSON schema. The server then checks the answer: ids the user cannot use are dropped (with a warning), people outside the chosen group are left out, item totals are reconciled with the receipt total (with a warning when the lines cannot reach it), a draft that is not itemized and names nobody takes the group's default split (`splits[].value` then carries its percentages or shares), `receiptId` is kept only when the user uploaded the receipt (only the uploader may attach it), and the result is a valid expense body. A draft becomes an expense only when the user saves it. `POST /receipts/{receiptId}/scan` remains for clients that only want the raw receipt lines.

### Offline Clients and Import

`POST /groups`, `POST /expenses` and `POST /payments` accept an optional client-generated `id` (UUID). Repeating the request with the same `id` returns the existing object as it is now (edited, or with `deleted: true` when it was deleted since) instead of creating a duplicate, so an offline outbox can retry safely, also while the first request is still running. An `id` that belongs to something the caller cannot see returns 409, and so does an `id` used for a different kind of object: an expense `id` sent to `/payments` or a payment `id` to `/expenses`, or a retry naming another `groupId`. Every such 409 has the same message, whatever the `id` names.

| Method | Path | Body | Response |
| ------ | ---- | ---- | -------- |
| POST | `/import` | `ImportRequest` (max 16 MB) | `{ data: { people: { localId: serverUserId }, categories, groups, expenses } }` |

```jsonc
// ImportRequest: everything recorded in local-only mode. All ids are UUIDs chosen by the device.
{ "meId": "uuid",                       // the local person that stands for the device owner
  "people": [{ "id": "uuid", "name": "Sam", "email": "sam@x.com" /* optional */ }],
  "groups": [{ "id": "uuid", "name": "Camping", "kind": "trip", "defaultCurrency": "EUR",
               "simplifyDebts": true, "emoji": "⛺", "color": "#00897B", "archived": false,
               "memberIds": ["uuid"],
               "formerMemberIds": ["uuid"] /* optional: people who left and are in its expenses */ }],
  "categories": [{ "id": "custom.<uuid>", "name": "Climbing", "icon": "fitness_center",
                   "group": "Entertainment", "deleted": false }],     // optional
  "expenses": [{ "id": "uuid", "kind": "expense" | "payment", ...ExpenseInput }] }
// groups[].defaultSplit is optional; its values are keyed by local person ids
```

Rules: runs in one transaction and sends no emails. People with an email resolve to the existing (or a newly invited) user, so their server id may differ from the local id: use the returned `people` map to rewrite local references. People without an email become placeholders that keep the local id. The caller becomes friends with everyone imported. Payments use `kind: "payment"` with one payer and one split (the recipient); an entry without `kind` is an expense, and any other value answers 400 on `expenses[i].kind`. Custom categories are created first with their device ids, so expenses can use them; deleted ones are created too and deleted once the expenses are in. A group's `defaultSplit` has its person ids remapped like `memberIds` and must match the group's members (send it only while it still applies). Two people in the bundle who resolve to the same server user (the same email, or your own email) are refused with 400 when both appear in one default split, among one expense's payers or splits, or in one item; as group members they simply join once. Validation errors name the failing item in `field`, for example `expenses[3].total` or `groups[2].memberIds[0]`, including ids that do not parse. Retrying the same import is safe. Optional `comments` (`{ id, expenseId, userId, body, createdAt }`) may be the caller's own or those of people without an account; one in the name of someone else with an account is refused.

Limits: one import may hold at most 1000 people, 200 custom categories, 500 groups and 20,000 expenses, and is refused with 409 when it would put someone in more than 1000 groups. Each account runs one import at a time (409 `CONFLICT` while another is running) and at most 10 an hour (429 `RATE_LIMITED`); the server runs at most two imports at once and answers 429 `RATE_LIMITED` to a third until one ends.

### Encrypted Accounts

Someone can turn on end-to-end encryption for their whole account ([how it works](encryption.md)). Their devices then keep everything as encrypted records, and every route for readable expenses, groups, friends, categories, activity, receipts, import, export and AI answers them 422 `ENCRYPTION_ON`. `Me` has `accountId` and `encrypted`. The keys are RSAuth's: the vault at `/api/auth/vault` and the keys of groups at `/api/auth/sharing`. None of the routes here takes an access token.

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/encryption` | | `{ data: { encrypted, state, blockers: [{ id, name }] } }` |
| POST | `/encryption/on` | `{ state }` | 204. Deletes the readable copy. 422 `ENCRYPTION_SHARED` while `blockers` has anyone, 409 when anything changed since `state` was read |
| POST | `/encryption/off` | `ImportRequest` | As `POST /import`. Brings everything back and deletes the encrypted copy in one transaction. 422 `ENCRYPTION_SHARED` while someone else is in one of the groups |
| POST | `/encryption/receipts` | As `POST /receipts` | As `POST /receipts`, before `/encryption/off` names the receipt |
| DELETE | `/encryption` | | 204. Deletes the encrypted copy of an account that is not encrypted, to start over |
| GET | `/sealed` | | List of Space, your own first made by this request |
| POST | `/sealed` | `{ id }` | 201 `{ data: Space }` for a group you just made at `/api/auth/sharing/groups` |
| DELETE | `/sealed/{spaceId}` | | 204. Managers only. Deletes the group, its records and its key |
| GET | `/sealed/{spaceId}/records` | `?after=&limit=` | `{ data: { records: [SealedRecord], more } }`, changes after a revision, at most 200 |
| POST | `/sealed/{spaceId}/records` | `{ records: [{ id, version, kid, sealed? }] }` | `{ data: { saved: [{ id, version }], conflicts: [SealedRecord] } }`. Without `sealed` it deletes. At most 200 |
| PUT | `/sealed/{spaceId}/files/{fileId}?kid=` | The encrypted bytes, at most 11 MB | 204 |
| GET, DELETE | `/sealed/{spaceId}/files/{fileId}` | | The bytes, or 204 |
| GET | `/sealed/{spaceId}/members` | | List of `{ id, name, email, avatarColor, joinedAt }`. `id` is the account's |
| DELETE | `/sealed/{spaceId}/members/{accountId}` | | 204. Yourself, or as a manager someone without the key |
| POST, DELETE | `/sealed/{spaceId}/invites` | | 201 `{ data: { token, expiresAt } }`, or 204 when it ends every link. Managers only |
| POST | `/sealed/join` | `{ token }` | `{ data: { space, inviterId, inviterName } }`. 422 `ENCRYPTION_REQUIRED` for an account without a vault |

```jsonc
// Space. The id is your account's id for your own space, else the id of the group's key.
{ "id": "uuid", "personal": false, "revision": 42 }
// SealedRecord. "sealed" is null once it is deleted, "author" once that account is gone.
{ "id": "uuid", "version": 3, "revision": 41, "author": "uuid" | null,
  "kid": "...", "sealed": "..." | null, "updatedAt": "2026-01-02T03:04:05.678Z" }
```

A change names the `version` it was made to, 0 for a new record. When the record changed since, it is not saved and comes back in `conflicts`. Data under a key that was replaced is refused with 422 `ENCRYPTION_KEY_REPLACED`: the device reads the vault or the group again and encrypts it with the new key.

A member's device gives a person who asked the group's key, which makes them invited (`accepted: false` in `GET /api/auth/sharing/groups`). They are a member, and `/sealed/{spaceId}` answers them, once their device checked the key and sent `POST /api/auth/sharing/groups/{id}/accept`. Whoever left or refused a group sends `/rejoin` there before a member can invite them again.

A space holds at most 100,000 records and 2 GB, a record 512 KB, a group 100 people, and an account 200 groups (409 `CONFLICT` beyond that). Each account may send 600 requests a minute to `/sealed`, 3000 files an hour and 10 switches an hour.

### Administration

Roles are `user`, `manager` (approves and declines people waiting to join) and `administrator` (everything below). None of these routes takes an access token. The last administrator cannot step down, be disabled or be deleted.

Sign-up modes:

| Mode | Who can join |
| --- | --- |
| `open` | Anyone |
| `invite` | The allowed list, people a member added by email, holders of a group invite link, and people an administrator or manager approved |
| `approval` | The allowed list, and anyone an administrator or manager approves. Invited people also wait |
| `closed` | Nobody new, not even the allowed list |

People who have joined always sign in. The allowed list holds addresses and whole domains (`@family.com`). `SIGNUP_MODE` and `SIGNUP_ALLOWED_DOMAINS` count until an administrator saves settings in the app.

| Method | Path | Body | Response |
| --- | --- | --- | --- |
| GET | `/admin/signup` | | administrator: `{ data: { mode, allowed: [], updatedAt? } }` |
| PUT | `/admin/signup` | `{ mode, allowed: [] }` | administrator: the saved settings (entries lowercased, `example.com` becomes `@example.com`) |
| GET | `/admin/requests` | `?status=pending\|approved\|declined&limit=&offset=` (pending by default) | administrator or manager: list of `{ id, email, name, status, requestedAt, decidedAt }`, newest first |
| POST | `/admin/requests/{requestId}/approve` | | administrator or manager: the request; the person is emailed. 409 while the mode is `closed` |
| POST | `/admin/requests/{requestId}/decline` | | administrator or manager: the request |
| GET | `/api/admin/users` | | administrator: accounts, from RSAuth |
| PATCH | `/api/admin/users/{id}` | role, disabled or display name | administrator: changes an account. Disabling ends its sessions and tokens |
| DELETE | `/api/admin/users/{id}` | | administrator: deletes the account and its email address. The name stays on shared expenses |

Administrators and managers get an `approvals` notification (email and push, each unless they turned it off) for a new request, unless another request was already waiting from less than an hour before. At most 500 requests wait at a time; beyond that, joining answers 429 `RATE_LIMITED`. A request nobody decides within 30 days is removed, and the person can ask again.

## MCP

The MCP server speaks Streamable HTTP at `/mcp` on the same host, with an access token as the bearer token; without one it answers 401. Each client address may send 300 requests a minute, and tools that change something count against the limits above. The `fairshare-mcp` program offers the same tools over standard input and output. See [MCP.md](MCP.md).
