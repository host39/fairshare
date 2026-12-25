# ADR-012: End-to-End Encryption for Whole Accounts

## Status

Accepted. It replaces the earlier answer to [#36](https://github.com/host39/fairshare/issues/36), which was no.

## Context

Whoever runs the server, or gets a copy of its database, can read every expense on it. The sibling apps let people encrypt their account so that only their devices can read it, with the keys and all cryptography from RSAuth. RSAuth can also give a shared collection a key of its own.

A server that cannot read expenses cannot check them either. The device can: the app already works without a server ([ADR-007](007-local-first.md)), so the rules for splits, balances and recurring expenses exist there.

## Decision

- Encryption is a switch for the whole account, off by default. There is no half encrypted account.
- A device keeps expenses, groups, comments, categories, activity and receipts as sealed records. The server stores them with an id, a version, the id of the key, who wrote them and when.
- Every encrypted group has a key of its own (an RSAuth group). Its managers hand the key to people who ask to join, who are in once their own device accepts it. Removing someone replaces the key.
- Everyone with an account in an encrypted group has encryption on. People without an account are names inside the encrypted records.
- The server refuses readable data for an encrypted account in its services and with database triggers, and refuses sealed data under a key that was replaced.
- The app and the server contain no cryptography of their own.
- The app expects the server to lie. What an answer can change on a device is in [A Server That Lies](../encryption.md#a-server-that-lies).

Alternatives not taken:

| Alternative | Why not |
| --- | --- |
| Encrypt only notes and receipts | Amounts, names and descriptions say as much |
| Encrypt single groups | People would have to know for each expense who can read it, and balances across groups need all of them |
| Mixed groups, with a readable copy for members without encryption | The server could read everything |
| Encryption on for everyone | Losing every device and the recovery key loses the history, which people have to accept knowingly |

## Consequences

### Positive

- Someone can use a server they do not trust with their expenses.
- The rules still exist once in Rust and once in Dart.

### Negative

- Members of an encrypted group trust each other's devices. The server cannot stop a changed app from writing a wrong expense. It records which account wrote it.
- The server still sees who shares a group with whom, how many records there are, about how large they are, and when they change.
- Emails, push messages, reminders, AI and assistants (MCP) do not work for encrypted accounts.
- Recurring expenses are booked when a member's device is on.

## Security Review

A review in December 2026 looked at what a dishonest server can reach.

| Finding | Severity | Now |
| --- | --- | --- |
| The server could name another account for a session, and the app then sent readable expenses | High | The account is fixed at sign-in, and an answer for another one is refused |
| A device forgot at the next sign-in that an account was encrypted when it was never unlocked there, when the secret store was unreadable, or when the server gave the account another id | High | Encrypted accounts are remembered outside the secret store as soon as they are seen, by id and email address. The address the person typed has to match |
| Old copies of a record were taken as new ones | Medium | Changes are counted inside the encryption |
| Someone removed from a group could, with the server, write records under the old key | Medium | Earlier keys are refused once everything under them was read |
| A device did not notice a server restored from a backup, and later changes were lost | Medium | The device reads everything again and sends what the server lost |
| A vault from before encryption was turned off could come back | Low | The device that turned encryption off keeps the count of the last vault |
| The server could refuse to turn encryption off, keep the signed end, and show it later. The app followed it without a question | Medium | The person has to confirm every end that their device did not make itself. The device asks the server first and signs nothing when it would refuse |
| A request could be held open past a sign-out and still change something | Medium | The guard reads the whole body and then checks the session again |
