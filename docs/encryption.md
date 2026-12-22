# End-to-End Encryption

Someone can encrypt their account so that only their own devices, and the people in their groups, can read their expenses. The server keeps what it cannot read. Why it works this way is in [ADR-012](adr/012-end-to-end-encryption.md), the routes are in the [API contract](API.md#encrypted-accounts).

The server side is built. The app does not offer it yet.

## Keys

All cryptography and every key come from [RSAuth](https://github.com/atb00ker/rsauth/blob/main/docs/integration.md#14-encrypting-application-data).

| Key | What it opens | Who has it |
| --- | --- | --- |
| The account's key | The person's own records: their categories, people and expenses outside groups | Their devices. The server keeps it wrapped with a passphrase and a recovery key |
| A group's key | The group's records and receipts | The devices of its members |

Nobody can recover an account after its passphrase and recovery key are both lost.

## What the Server Stores

A **space** is a set of records that share one key: one for each encrypted account, with the account's id, and one for each encrypted group, with the id of the group's key.

| Stored readable | Stored sealed |
| --- | --- |
| The id and version of each record, when it changed and which account wrote it | What kind of record it is, and everything in it |
| The size of receipts and records | Receipts |
| Who is in a group, or asked to join it | The names of groups and of people without an account |
| Names, email addresses and settings of accounts | |

## Turning It On and Off

1. The device reads `GET /encryption`, which names the current `state`, and everything the account can see.
2. It makes the vault and a key for each group, and uploads the sealed records and receipts.
3. `POST /encryption/on` with that `state` deletes the readable copy. It is refused when anything changed since, so nothing is lost.

This is refused while the person shares a current group with another account or has a balance with one: the others could no longer read it. Expenses outside groups that are settled stay readable for the other accounts in them.

Turning it off goes the other way with `POST /encryption/off`, and the vault is deleted last. It is refused while someone else is in an encrypted group of the account.

## Groups

1. A manager makes a link. The person who opens it asks to join, and the group's managers see the request.
2. The two compare the codes of their keys. This is what stops a dishonest server from handing out a key of its own.
3. The manager's device gives the new member the group's key. The member can then read the group's history.

Removing someone, or their leaving, gives the group a new key. They keep what they already read, and the server refuses to give them anything else.

## What Is Not Available

- Emails, push messages and reminders about expenses.
- Receipt reading and drafts with AI.
- Assistants (MCP) and access tokens.
- Sharing with people whose account is not encrypted.
