# ADR-008: Joining and Administration

## Status

Accepted

## Context

Whoever runs a server decides who may join, without editing variables and restarting: open it for a weekend, keep strangers out, or approve people one by one. Trusted friends should be able to help with approvals without being able to change everything. Accounts sometimes have to be shut off while the people who share expenses with them keep correct balances.

## Decision

- **Roles** are RSAuth's: `user`, `manager` and `administrator`. Managers approve and decline people who wait. Administrators also change the sign-up settings, roles and accounts. There is always at least one administrator.
- **Sign-up modes** are `open`, `invite`, `approval` and `closed`. `SIGNUP_MODE` and `SIGNUP_ALLOWED_DOMAINS` count until an administrator saves settings in the app; after that the database does.
- **In invite mode a group invite link also lets someone onto the server**, and any member can make one. That is deliberate: members bring their own friends and family. A link lasts 14 days, a group has at most 20 at a time, every member sees and can revoke them, and a link stops working when its creator leaves the group or loses their account. Someone who wants to admit everyone personally uses `approval`, where links do not let anyone onto the server.
- **In approval mode** people prove their address first, then wait. An approval also counts in invite mode, so changing the mode does not strand anyone.
- **Someone refused in invite mode leaves nothing behind.** The pending account is removed, so strangers cannot fill the server with accounts. With an invite link they sign in again.
- **Disabling** ends an account's sessions and tokens and keeps everything else. **Deleting** it also removes the email address. The name stays on shared expenses either way, because other people's balances depend on them.
- **Other people never learn** that an account is disabled.
- **When no administrator can sign in**, whoever runs the server makes one in the database ([how](../HOSTING.md#when-no-administrator-can-sign-in)). Someone who can do that owns the data anyway, so a special command would add code and no safety.

## Consequences

### Positive

- Balances never change when an account ends.

### Negative

- A person refused in invite mode who gets a link later needs a second sign-in code.
