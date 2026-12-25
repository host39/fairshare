# ADR-003: Sign-In With RSAuth

## Status

Accepted

## Context

Splitting expenses needs identity, not passwords. Everyone has email, and people are often added by email before they join. The Go server had its own codes, sessions and tokens, which is a lot of security code to keep right.

## Decision

- [RSAuth](https://github.com/atb00ker/rsauth) does sign-in, sessions, access tokens, roles and account administration, in the same process and database (schema `auth`). `packages/middleware` is the only crate besides the wiring that knows it.
- **Email codes are the default.** Passwords, OpenID Connect and passkeys are built in and off.
- **An account is not a person.** `people` holds everyone expenses mention, with or without an account. A person gets their account's id when they join. Someone added by email who joins later keeps the expenses recorded for them.
- **Signing in proves an address, joining lets someone in.** RSAuth opens every new account as pending. `POST /join` applies [the sign-up mode](008-joining-and-administration.md). Settings that would make RSAuth open active accounts by itself stop the start.
- **The first administrator needs the setup token**, which only whoever runs the server knows. Being first is not enough, because scanners find a new HTTPS name within minutes.
- **Access tokens** have scopes (`read`, `write`) and end after a year at most. They cannot reach administration, push devices or other tokens. Their owner's role gives them nothing extra.
- The account is read from the database on every request, and again once the request's body has arrived, so a disabled account or a revoked token stops at once. The size limit of a route is a layer outside this guard.
- **Sign-ins are made for the server's address.** It comes from `BASE_URL`, so there is one address to configure. Email codes need nothing in the apps for this. A password, passkey or OpenID Connect sign-in does, and the apps would have to bind it to the address they send to.

## Consequences

### Positive

- No password to store or leak in the default setup, and bearer tokens leave no room for CSRF.
- A leaked token cannot make another token or change who may join.

### Negative

- Signing in by email needs a working mail server. Development uses a mail catcher.
- RSAuth counts requests per address in memory, so a restart resets those counts. Codes per address are counted in the database.
