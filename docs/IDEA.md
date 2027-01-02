# Fairshare Idea

## The Product

Fairshare answers who paid, who owes and how a group can settle up. The same product covers a person keeping a private local book and a group sharing bills through a self-hosted server. Expense participants may start as placeholders and later claim an invitation without losing their recorded history.

## Users and Goals

1. A person must be able to record an expense, choose a split and understand the resulting balances.
2. Friends and group members must be able to inspect relevant expenses, fix errors, track settlements and see appropriate activity.
3. A book owner must be able to work locally and export a copy. A connected user must be able to choose supported privacy settings and inspect device access.
4. An administrator must be able to run a private instance and control joining and user status without requiring paid feature tiers.

## Product Rules

Calculate in integer currency minor units and keep balances of different currencies separate. Distinguish shared expenses from an individual's private records. Installing a client or accepting an invitation must never duplicate historical debt. Current local and server ledger behavior must be preserved through any future alignment. Shared history cannot be made private by only one participant's setting.

See [Features](FEATURE.md) for precise behavior and [the companion document](ARCHITECTURE.md) for its context.
