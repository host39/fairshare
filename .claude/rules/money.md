---
paths:
  - "packages/core/**/*.rs"
  - "packages/contracts/**/*.rs"
  - "packages/ledger/**/*.dart"
  - "packages/client/**/*.dart"
---

# Money

- Amounts are whole minor units (`i64` in Rust, `int` in Dart) together with a currency code.
- Never parse, store or compute money with floats. Convert what people type with exact decimal parsing (`fairshare_core::shared::money`).
- Split values (percentages, shares, exact amounts as typed) travel as decimal text. Clients keep them as text.
- Divide a total with the allocation helpers in `shared/money`, which make the parts add up to it.
- Balances are per currency. Never add amounts of different currencies.
