# Data on the Server

What a Fairshare server stores, field by field, and what [end-to-end encryption](encryption.md) covers. This page follows the schema and the code as of December 2026. Accounts, sessions and keys are in [RSAuth's page](https://github.com/atb00ker/rsauth/blob/main/docs/server-data.md).

Without a server everything stays on the device. With one, encryption is a switch for the whole account and off by default.

## Fields

| Data | Fields | Encryption off | Encryption on |
| --- | --- | --- | --- |
| Expenses and payments | Description, amounts, tax, tip, date, currency, category, notes, items, recurrence | Readable | Encrypted |
| Shares | Who paid and who owes what | Readable | Encrypted |
| Comments | Text, author, time | Readable | Encrypted. The server records which account wrote a record |
| Groups | Name, kind, currency, emoji, color, default split | Readable | Encrypted |
| Own categories | Name, icon, group | Readable | Encrypted |
| Activity | Who did what, with names and amounts | Readable | Encrypted |
| People without an account | Name, and an email address if they were invited | Readable | Encrypted as names in the records |
| Receipts | Picture, in the database, a folder or S3 | Readable | Encrypted |
| Receipts | Size, type, who uploaded it | Readable | Only the size and time |
| Reminders | Who reminded whom, and when | Readable | Not available |

## Fields That Are Never Encrypted

| Field | Why the server needs it | What it tells |
| --- | --- | --- |
| `people.name`, `email` | Shows people to each other, and signs them in by email | Who has an account here |
| `people`: currency, time zone, color, picture from Gravatar, notification choices | Profile and mail | Settings of the person |
| `friendships` | People find each other | Removed when encryption is turned on |
| `sealed_records`: `id`, `version`, `author_id`, `updated_at`, `kid`, size | Sync, conflicts and replaced keys | When somebody works, and who wrote in which group. Not what kind of record it is |
| `sealed_spaces` | One for each account and each group | Number of groups, records and bytes |
| `sealed_members`, `sealed_invitations` | Decides who may read | Who shares a group with whom, and open invitations. The token is hashed |
| `sealed_files` | Checks access and storage | Number, exact size and time of receipts |
| `push_devices` | Sends push messages | Address of the push service, label, and keys for the message |
| `join_requests`, `signup_settings` | Administrators approve accounts | Email address and name of whoever asked, the decision, and the allowed addresses |
| `quotas` | Limits invitations, reminders and scans | Who used how much of a limit, until its window ends |

## Where End-to-End Encryption Does Not Apply

| Case | Why |
| --- | --- |
| Emails, push messages and reminders about expenses | The server would have to read the expense. They are off |
| Reading receipts and drafts with AI | The AI provider needs the picture, the text and the names of the person's people. Off for encrypted accounts |
| Assistants (MCP) and access tokens | They read through the server. Off for encrypted accounts |
| Groups with somebody without encryption | That person has no key |
| Sign-in by email | The server sends the code |
| Exchange rates | Public data |

## Leftovers and Copies

- Turning encryption on deletes the person's groups, expenses, friendships, reminders, categories and activity.
- Settled expenses outside groups that another account takes part in stay readable, because they are that person's too. So do groups that the person left before.
- A receipt that no expense uses any more goes with the next clean-up, after a day at most.
- The [backup service](HOSTING.md#backups) keeps readable copies from before for `BACKUP_KEEP_DAYS` (14). Write-ahead logs and unused space in PostgreSQL can hold them too.
- The request log has the method, path, status and duration of each request. The path of an invitation (`/api/v1/invites/<token>`) contains its token.

## Differences From the Design

Found while writing this page and not changed.

1. [Hosting](HOSTING.md) says that the server's own log leaves the tokens of invite links out. The request log writes the whole path, so the token is in it when somebody opens or accepts an invitation.
2. RSAuth seals display names in the database, and Hosting says that a restored database cannot show names without `AUTH_ENCRYPTION_KEY`. Fairshare keeps its own readable copy in `people.name`, also for encrypted accounts.
3. Neither the encryption page nor Hosting says that backups from before encryption stay readable until they expire.
