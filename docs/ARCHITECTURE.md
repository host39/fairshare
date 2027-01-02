# Fairshare Architecture

## Application and Persistence

The Flutter web and Android clients expose the local book and the connected service through the same product flows. The local ledger owns on-device state and works without sign-in. The Rust service owns connected accounts, invite claims, shared expenses, balances and scoped access. PostgreSQL retains connected records and activity. Keep money and split rules in a domain layer rather than embedding them in UI formatting.

Model participants separately from login identities so invite acceptance attaches the account to the existing participant. Track currencies per expense and calculate settlements within each currency. Treat a submitted settlement or expense mutation as one checked transaction. Respect expected revisions and permissions on the underlying expense and its group.

## Privacy and Optional Services

Use RSAuth for enrollment and session authority. The optional vault seals eligible private material. Shared group or friendship records that another account still needs can remain readable by the service under the rules in the feature specification. Migration, backup and recovery must preserve that distinction. Clean up orphaned receipt files independently of the expense lifecycle. Local and portable exports may contain readable records, so the owner controls their copies.

Configure push, mail and assistant integrations at deployment. Operate ordinary expense and settlement workflows without requiring AI. Before a model receives a bill or expense context, respect the configured service and data access boundary. Token scopes apply to every MCP or API action.

## Verification

Check rounding and exact totals, multiple currencies, non-member visibility, invitation conversion, turn-on and recovery of optional encryption, concurrent edits, export/import and restore across local and hosted stores. Measure release-native push and representative deployment integrations separately.

See [Features](FEATURE.md) for precise behavior and [the companion document](IDEA.md) for its context.
