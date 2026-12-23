# Requirements Coverage

What covers each requirement in [requirements.md](requirements.md), as of December 2026. "Server" means the Rust server in this repository. A test is named where one proves the point.

## Requirements

| Requirement | State | Where |
| --- | --- | --- |
| Mature the prototype, do not add features | Kept | The server does what the Go server did. [Left out on purpose](#left-out-on-purpose) lists the exceptions |
| Decide what counts as parity and exercise the core workflows | Done | [Parity baseline](#parity-baseline) ([#31](https://github.com/host39/fairshare/issues/31)) |
| Equal calculations | Done | `spec/vectors.json` runs against the Rust rules (`packages/core/tests/vectors.rs`) and the Dart ones (`packages/ledger/test`) |
| Keep existing information usable | Deferred by the owner | Nothing is released, so the schema starts empty ([#32](https://github.com/host39/fairshare/issues/32), [#40](https://github.com/host39/fairshare/issues/40)). What someone recorded on their device can still be uploaded (`a_device_brings_its_history`) |
| Sign in with RSAuth | Done on the server | [ADR-003](../adr/003-authentication.md) |
| People see only what they are meant to | Done | `outsiders_see_nothing`, `outsiders_find_nothing`, `former_members_only_read_their_own` |
| Keep a usable client | Done | The Flutter app stays and signs in to this server ([#34](https://github.com/host39/fairshare/issues/34)) |
| A brand kit from the existing logo | Done | [Brand kit](../brand/README.md), used by every app ([#35](https://github.com/host39/fairshare/issues/35)) |
| Decide on end-to-end encryption separately | Decided: yes, per account | [ADR-012](../adr/012-end-to-end-encryption.md) ([#36](https://github.com/host39/fairshare/issues/36)) |
| A user signs in on the migrated release and completes an expense workflow | Done | Over HTTP in `apps/api/tests/http`, in the app with `make app-e2e` |

## Parity Baseline

The Go server on the branch `v1` is the baseline: its [API contract](https://github.com/host39/fairshare/blob/v1/docs/API.md), its tests and the November 2026 audit in #40. These are the workflows that had to survive, and the tests that show they did. The database and HTTP tests run on PostgreSQL.

| Workflow | Tests |
| --- | --- |
| Join: open, invite, approval, closed, an allowed list | `invited_people_get_in`, `staff_decide_who_joins`, `administrators_change_the_rules`, `an_account_waits_until_an_administrator_lets_it_in` |
| Groups: create, invite by link, leave, remove, archive, delete | `links_let_people_in`, `an_invite_link_lets_someone_in`, `unsettled_groups_keep_everyone`, `only_the_creator_deletes_while_there`, `the_last_member_stays` |
| People by name or email before they join | `invited_people_keep_their_expenses`, `adding_someone_reveals_nothing_about_their_account` |
| Expenses with every split, several payers, items, tax and tip | `splits` in the vectors, `everything_about_an_expense_is_kept` |
| Default split of a group | `default_splits`, `default_splits_wait_for_their_members`, `a_draft_starts_with_the_group_default` |
| Edit, delete, restore, comment | `edits_check_the_version`, `an_edit_of_an_old_version_is_refused`, `an_edit_never_undoes_a_delete`, `former_members_only_read_their_own` |
| Balances, simplified debts, settling up | `settles_groups`, `sheets`, `friends_stay_until_they_are_settled` |
| Recurring expenses | `repeats`, `the_schedule_moves_to_the_newest_copy`, `servers_book_each_date_once`, `a_long_pause_books_a_few`, `a_series_ends_with_its_people` |
| Categories, search, statistics, activity, CSV | `categories_belong_to_who_made_them`, `lists_filter_what_people_see`, `statistics_leave_out_payments`, `feed`, `exports_every_expense_once` |
| Receipts and AI drafts | `receipts_follow_their_expense`, `pictures_are_checked_and_served_privately`, `claude_drafts_an_expense`, `openai_drafts_an_expense`, `conversions` |
| Email, push and reminders | `people_hear_what_they_want`, `reminders_are_rare`, `matches_the_standard`, `signing_out_forgets_the_device` |
| Upload from the device | `a_device_brings_its_history`, `a_bad_import_leaves_nothing`, `sending_twice_saves_once` |
| Assistants | `assistants_act_as_whoever_sent_the_token`, and the tests in `packages/mcp` |

## Audit Results

The behaviour #40 asks to keep.

| Behaviour | Tests |
| --- | --- |
| Strict settings at the start | `reads_switches_strictly`, `reports_every_invalid_value`, `needs_a_public_address` |
| Weak or published secrets stop the start | `refuses_sample_secrets_where_people_sign_in`, and RSAuth's own checks |
| `SIGNUP_ALLOWED_DOMAINS` takes domains only | `reads_who_may_join` |
| Forwarded addresses only from trusted proxies | `believes_forwarded_addresses_from_trusted_proxies_only`. A list of proxies replaces the hop count |
| Who may become the first administrator | RSAuth's setup token replaces `ADMIN_EMAIL` |
| No administration through assistants | The tools are gone, and `access_tokens_reach_the_data_but_not_the_account` |
| Encrypted accounts: nothing readable is left, one key per group, removed people read nothing new | `an_encrypted_account_leaves_nothing_readable`, `whoever_shares_readable_expenses_cannot_encrypt`, `a_group_is_read_only_with_its_key`, `files_stay_with_their_space` |
| `S3_ENDPOINT` decides between HTTP and TLS | `reads_an_s3_bucket` |
| Integer amounts, split values as text | `amounts_are_integers_and_split_values_text` |
| Paging | `lists_are_paged` |
| Hidden objects answer 404 | `outsiders_see_nothing` |
| Nothing after the JSON value, dates from 2000 to a year ahead, one envelope for refusals | `refusals_share_one_envelope`, and `splits` in the vectors |
| A token cannot manage tokens | `access_tokens_reach_the_data_but_not_the_account` |
| Bounded imports, written in batches | `imports_are_counted_per_person`, `a_device_brings_its_history` |
| Limits | `quotas_hold_under_load`, `invitations_are_limited`, `counted_things_stop_at_their_limit`, `nobody_joins_too_many_groups`, `waiting_receipts_are_capped`, `devices_are_capped`, `scans_and_drafts_share_one_budget`, `expense_writes_share_one_budget`, `reaching_people_shares_one_budget`, `invite_previews_are_counted_per_address`, `asks_for_a_token_and_limits_each_address`. RSAuth limits sign-in codes |
| Large text on a small phone | `nothing overflows on a small phone with large text` |
| The web app works under its content security policy | `serves_the_web_app_next_to_the_api`, and by hand in a browser: signing in, browsing and attaching a receipt |
| Two devices, one offline, edit the same expense | `an offline edit of a version changed since is not saved` |

The open choices of #40 are settled in [ADR-011](../adr/011-choices-for-the-rust-server.md).

## Left Out on Purpose

| What | Why |
| --- | --- |
| AWS Lambda and Google Cloud Run | [ADR-010](../adr/010-hosting.md) |
| Administration tools for assistants | [ADR-004](../adr/004-mcp-server.md) |
| Editing an expense after someone in it left | [ADR-011](../adr/011-choices-for-the-rust-server.md) |
| Disabling an account keeps its email address | RSAuth keeps it until the account is deleted, so enabling it again needs no second proof |

## Not Checked Yet

These need a real host, device or mailbox, and nobody has done them with this server.

- A release: archives, notices, the APK on an emulator, the image in the registry.
- Render, and a proxy in front of the server on a real domain.
- Email through a real provider, push to a real phone or browser, and a receipt read by a real AI provider.
- The apps against this server on a real phone.
