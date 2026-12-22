# ADR-012: No End-to-End Encryption for Shared Expenses

## Status

Accepted. The owner can overrule it. The question was [#36](https://github.com/host39/fairshare/issues/36).

## Context

With end-to-end encryption the server would store expenses it cannot read. The sibling Taskies offers that, so the question came up for Fairshare. It protects against whoever runs the server or gets a copy of its database. It does not protect against the other people in a group, who have to read the expenses.

Fairshare is self-hosted. The person who runs the server is usually in the group.

## What It Would Cost

| Part | With encryption |
| --- | --- |
| Rules | The server could no longer check that shares add up, that a balance is settled before someone leaves, or that an edit is allowed. Every client would have to be trusted, and a broken or hostile one could corrupt a group's money for everyone |
| People without an account | Someone added by name or email has no key. Expenses recorded for them could not be encrypted to them until they join, and then someone else has to hand them the key |
| Joining and leaving | An invite link would have to carry the group's key. Removing someone means a new key for everyone else, and they keep what they have already read |
| Lost devices | Losing every device and the recovery key loses the history |
| Emails, push and reminders | No amounts or descriptions |
| Recurring expenses | Booked only when a member's device is on |
| AI receipts, MCP over HTTP, search and statistics on the server | Gone, or moved into every client |
| What still shows | Who shares groups with whom, when, and how often |

## Decision

**No.** What a split-expense server is for, agreeing on the numbers and keeping them right, is what the server could no longer do. The gain is small when the group runs its own server.

What protects the data instead:

- People who want nobody else to hold their data use the app without a server ([ADR-007](007-local-first.md)).
- Traffic is encrypted. The server refuses mail servers without TLS outside development, and sends HSTS when `BASE_URL` is HTTPS.
- Codes, session and access tokens and invite links are stored only as hashes. RSAuth encrypts the display names of accounts.
- Whoever runs the server should encrypt its disk and the copies of its backups ([hosting](../HOSTING.md#security-checklist)).

**When to look again**: when people start using servers run by someone they do not know. Then the first candidates are notes and receipt pictures, which no rule reads, and not the amounts.

## Consequences

### Positive

- One set of rules, checked in one place.

### Negative

- Whoever runs the server can read the expenses on it. The hosting guide says so.
