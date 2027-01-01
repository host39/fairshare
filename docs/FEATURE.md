# Fairshare Features

## Scope and Shared Rules

Fairshare tracks what people paid, what they owe and how to settle up, with one feature tier. The Flutter web and Android apps support local on-device books and a connected self-hosted mode. A connected account may enable end-to-end encryption subject to the limits below. A person added by name is a placeholder without sign-in. An invited email can become an account while retaining its expense history. Group members manage their groups. Managers approve join requests; administrators also manage instance access policy and accounts.

Money is an integer in a currency's minor units. For example, 1,250 means USD 12.50 or JPY 1,250. A positive balance means the caller is owed money. The group currency or personal default sets the currency for new records in the app. Existing or explicit API currencies remain separate balances. Dates are YYYY-MM-DD, and timestamps are RFC 3339 UTC. Authorized clients use bearer sessions or scoped personal tokens where permitted. Hidden entities return 404, forbidden actions on a visible entity return 403, and conflicting state returns 409. JSON lists return items and the unpaged total, with a limit up to 200 and offset default zero. Expenses, activity and access requests default to 50 per page.

## Feature Index

| ID | Outcome | Status | Applies to |
| --- | --- | --- | --- |
| [F-001](#f-001-track-expenses-on-one-device) | Track expenses on one device | Supported | Web and Android local users |
| [F-002](#f-002-sign-in-and-join-a-server) | Sign in and join a server | Supported | Connected web and Android users |
| [F-003](#f-003-manage-accounts-and-preferences) | Manage accounts and preferences | Supported | Connected users, managers and administrators |
| [F-004](#f-004-host-back-up-and-restore-the-installation) | Host, back up and restore the installation | Supported | Operators |
| [F-005](#f-005-add-and-remove-friends) | Add and remove friends | Supported | Local and connected users |
| [F-006](#f-006-manage-group-settings-and-membership) | Manage group settings and membership | Supported | Group members |
| [F-007](#f-007-invite-a-member-by-link-or-qr) | Invite a member by link or QR | Supported | Connected group members and recipients |
| [F-008](#f-008-set-a-default-split-for-future-expenses) | Set a default split for future expenses | Supported | Group members, supported assistants and draft users |
| [F-009](#f-009-book-an-expense-with-one-or-more-payers) | Book an expense with one or more payers | Supported | Group members and eligible non-group participants |
| [F-010](#f-010-calculate-all-split-methods) | Calculate all split methods | Supported | Local and connected expense entry |
| [F-011](#f-011-edit-delete-restore-and-comment-on-an-expense) | Edit, delete, restore and comment on an expense | Supported | Authorized participants or group members |
| [F-012](#f-012-record-recurring-costs) | Record recurring costs | Supported | Local and connected users |
| [F-013](#f-013-view-balances-and-record-settle-up-payments) | View balances and record settle-up payments | Supported | Local and connected users |
| [F-014](#f-014-search-costs-and-read-activity-and-statistics) | Search costs and read activity and statistics | Supported | Local and connected users |
| [F-015](#f-015-create-categories-and-export-group-csv) | Create categories and export group CSV | Supported | Local and connected users |
| [F-016](#f-016-receive-notifications-or-send-a-settlement-reminder) | Receive notifications or send a settlement reminder | Supported | Connected readable accounts, web and Android push where configured |
| [F-017](#f-017-attach-and-protect-receipt-images) | Attach and protect receipt images | Supported | Connected readable accounts and local receipt workflows |
| [F-018](#f-018-turn-a-receipt-or-prompt-into-an-editable-draft) | Turn a receipt or prompt into an editable draft | Supported | Operator-configured AI for connected readable accounts |
| [F-019](#f-019-connect-an-mcp-client) | Connect an MCP client | Supported | Connected readable accounts and operator-enabled endpoints |
| [F-020](#f-020-sync-and-import-local-history) | Sync and import local history | Supported | Connected readable accounts and local data owners |
| [F-021](#f-021-turn-optional-end-to-end-encryption-on-and-off) | Turn optional end-to-end encryption on and off | Supported | Connected account owners with a compatible instance |
| [F-022](#f-022-share-and-sync-an-encrypted-group) | Share and sync an encrypted group | Supported | Members of encrypted groups |
| [F-023](#f-023-allow-encrypted-group-participation-without-manual-code-comparison) | Allow encrypted group participation without manual code comparison | Required | Encrypted group members and joiners |
| [F-024](#f-024-name-the-encryption-setting-and-offer-a-new-account-default) | Name the encryption setting and offer a new-account default | Required | Connected accounts and server operators |

## Set Up and Manage Access

### F-001 Track expenses on one device

**Supported** for Web and Android local users.

Choose Use on This Device to create people, groups, expenses and balances without signing in. Keep records on that device and work offline. The connected mode additionally queues eligible changes while offline and syncs when it returns. Local reminders can be shared as text. Available interface choices include light/dark appearance and accent color.

**Acceptance.** Disconnect from the network, add a local group and an expense, restart and see the same owed amount with no account required.

### F-002 Sign in and join a server

**Supported** for Connected web and Android users.

Select the Fairshare server, request a one-time code by email, and submit the code or the email link. The start request gives the same response per address. Signing in proves the address; a new account submits a join request. Open admits anyone; Invite admits allowed addresses/domains, people added by email, valid link holders and individually approved people; Approval admits an allowed person or waits for staff even if invited; Closed refuses new users. Waiting users can check status again without duplicating the request. Existing admitted accounts can sign in. The first administrator requires the operator's setup token.

**Acceptance.** In Approval mode, sign in with a new invited address outside the allowed list. An authorized manager approves the request, and the user can then open their groups. Before approval, data requests return ACCOUNT_PENDING.

### F-003 Manage accounts and preferences

**Supported** for Connected users, managers and administrators.

Set display name, default currency, time zone, avatar color and optional Gravatar where the host permits it. Initials show when the image is unavailable. Review or end sessions and sign out; sign-out removes push devices tied to the session. Administrators edit allowed addresses and domains, set join mode, and update, disable, re-enable or delete accounts. Disabling revokes sessions and tokens; deletion clears the address while shared books retain a name. Preserve a last administrator. Managers can approve or decline join requests, but cannot change instance policy. At most 500 requests may wait, with undecided requests expiring after 30 days. Only an authorized account session reaches administrative operations.

**Acceptance.** Disable a test account with a live API token. Both session and token cease to work. Attempt to disable the last administrator and verify it is refused.

### F-004 Host, back up and restore the installation

**Supported** for Operators.

Run a self-hosted server with PostgreSQL, configure a public address and supported mail and file storage, and confirm liveness and database readiness. The Compose backup service saves the database and receipts at startup and daily. Keep completed backups for 14 days by default, and retain the last good backup if a later attempt fails. Back up the deployment environment separately. Restore the matching installation and check account access and receipts before reopening. Administration has a recovery procedure for a site with no sign-in-capable administrator. A local browser app shell can reopen offline, and release assets use the existing Fairshare brand across supported app surfaces.

**Acceptance.** Restore a disposable instance containing an expense with a receipt, sign in as an eligible member, and verify its previous amount and attachment are present.

## People and Groups

### F-005 Add and remove friends

**Supported** for Local and connected users.

Add a person by email or create a name-only placeholder. An invited user retains their history upon first login. Give a placeholder you created an unused email to invite them; an existing email/account cannot absorb that placeholder. See friend balances across shared groups and non-group costs, with group breakdowns. Remove a friend after settling all balances. If the connection exists only through a shared group, leave that group instead. Hosted accounts can own up to 1,000 placeholders.

**Acceptance.** Add Sam as a name-only friend, split an expense with them, add an unused email and complete sign-in. The existing balance remains with Sam's account.

### F-006 Manage group settings and membership

**Supported** for Group members.

Create a Home, Trip, Couple or Other group with name, currency, color, icon or entered emoji and optional debt simplification. Change currency for future items only. Add people by email or name and list active or archived groups. A group can have 100 members, including the creator, and a person can join up to 1,000 groups including archives. Members can leave or remove a member only when the affected member is settled and at least one sign-in-capable member remains. The creator may delete a settled group; when they are no longer a member any remaining member may delete it. Deletion removes the related records for everyone and leaves a deletion event in the remaining members' feeds.

**Acceptance.** Try removing a member with a nonzero group balance. After recording their settlement, remove them and verify they retain read access to their own historical expenses.

### F-007 Invite a member by link or QR

**Supported** for Connected group members and recipients.

An unarchived group can have up to 20 usable reusable invite links. A link lasts 14 days, is shown only when created and can be encoded as a QR code. A public, rate-limited preview shows the group's name, visual identity, size and inviter. Archive, revocation, expiration, disablement or departure of the creator makes the link unusable. An eligible recipient signs in or joins the server, then accepts; already being a member is an idempotent success. A full group returns a conflict.

**Acceptance.** Create a link, accept it twice as one recipient, and see one membership. Revoke it and confirm its public preview returns 404.

### F-008 Set a default split for future expenses

**Supported** for Group members, supported assistants and draft users.

Configure Equal across all current members or a Percent or Shares map of every current member. Percent values add to exactly 100 and shares add to more than zero. Values are nonnegative decimal strings with up to four fractional places; zero opts that person out. A membership change suspends a partial map until membership matches again or a new default is saved. New expenses and eligible AI or MCP drafts prefill the active default, which users can override. Existing expenses keep their split.

**Acceptance.** Set a 60/40 default for two people. Add a third and verify no 60/40 default is applied to a new draft. Historical expenses keep their shares.

## Expense Ledger and Settlements

### F-009 Book an expense with one or more payers

**Supported** for Group members and eligible non-group participants.

Record description, amount, date, category, notes, optional receipt and recurrence. A group member may create an expense without participating in it. In non-group expenses the creator participates, uses friends and each resulting debtor must have a connection to each creditor through friendship or shared group. Payer amounts must sum to the total. The date defaults to today's UTC date and accepts 2000-01-01 through one year after today. Explicit amounts are integer minor units, with up to 200 payers and 200 split entries. Multiple payers use the same currency as the expense.

**Acceptance.** For a 9,000-minor-unit trip bill, record two 4,500 payers and three equally charged people. Each owes 3,000 and the balance effects sum to zero. An expense with 8,999 of payer amounts is rejected.

### F-010 Calculate all split methods

**Supported** for Local and connected expense entry.

| Method | What the user provides | Result |
| --- | --- | --- |
| Equal | Participating users | Divide the whole total evenly |
| Exact | Individual owed amounts | Require the amounts to sum to the total |
| Percent | Percentages | Require exactly 100 in total |
| Shares | Positive weights | Divide proportionally by weights |
| Adjustment | Individual positive or negative minor-unit adjustments | Apply adjustments then divide the remaining amount evenly |
| Itemized | Items, assigned users, tax and tip | Split each item evenly, then distribute tax and tip proportional to item subtotals |

Allocate exact proportional shares, floor them and distribute the remaining minor units to the largest fractional remainders, breaking equal remainders by input order. Equal splits therefore give extra units to the earliest participants. Values provided for non-itemized splits use decimal strings with at most 20 characters and four decimal places, trimmed and without exponents or fractions. An itemized bill has at most 200 items and 200 participants per item; item amounts, tax and tip must sum to the total.

**Acceptance.** Split 100 minor units equally among three people and verify the input order receives 34, 33 and 33. An exact split totaling 99 fails.

### F-011 Edit, delete, restore and comment on an expense

**Supported** for Authorized participants or group members.

Expense updates replace the editable fields. An omitted date keeps the existing one. A provided RFC 3339 UTC `updatedAt` detects stale edits. A replay that would make no change succeeds unchanged; changing a deleted expense fails even without a revision. Delete moves the item out of ordinary lists; undo or restore returns it. Former members can read their own expenses, payments and comments but cannot change or comment on them. Any edit, delete or restore that would affect a departed group participant fails. Comments are oldest first, up to 500 per expense. Their authors can delete their own comments; other readers cannot.

**Acceptance.** Edit an expense from one browser and submit a different change from a second with its old version. See conflict and no overwrite. Delete and restore the refreshed expense and see the original shares.

### F-012 Record recurring costs

**Supported** for Local and connected users.

Expenses can repeat weekly, every two weeks, monthly or yearly. Each date produces one new record and moves the schedule to the newest copy. Editing its date moves the series anchor. Monthly and yearly occurrences keep their original day if available, or the last date of a shorter month. After a long pause book the 12 most recent missed occurrences only. A group recurrence stops if a participant leaves; a non-group series stops when the required relationships are gone. Record a stopped event.

**Acceptance.** Set a monthly expense for 31 January. It books once on 28 February and once on 31 March in a non-leap year. Re-running the same job creates no duplicate.

### F-013 View balances and record settle-up payments

**Supported** for Local and connected users.

Show paid minus owed by person and currency, net group balances, and debts. Ordinary balances preserve the pairs from expenses and payments, offsetting opposing pairwise debts within each currency. With Simplify Debts enabled, the largest remaining debtor pays the largest remaining creditor, with equal amounts ordered by account ID, until the group balances are settled in each currency. Record a payment from one person to one other as a ledger item. Payments always use description Payment and payment category and never recur. Editing a payment retains its two-person shape. Record settle-up only; actual movement of funds happens outside the ledger.

**Acceptance.** Add two debts in the same currency, display simplified settlement, then record the proposed transfers. All those balances reach zero and unrelated currency balances stay unchanged.

## Review, Export and Notify

### F-014 Search costs and read activity and statistics

**Supported** for Local and connected users.

Search and filter expenses by group, friend, text, category, date range, expense/payment type and deleted state. Show expense lists newest date first, activity newest first, and charts by category, month and member. Stats sum the caller's share, or the whole group spending when scoped to a group. Ignore payments in spending figures. Report only what the caller can access. Activity includes ledger changes, friend/group membership, reminders and comments.

**Acceptance.** Add a 20.00 expense and a 10.00 repayment. The payment appears in the ledger and activity, while spending stays 20.00 for the group.

### F-015 Create categories and export group CSV

**Supported** for Local and connected users.

Select built-ins or create up to 200 personal categories with a 1–40 character normalized name, supported icon and display group. A category used by shared expenses is visible to their readers, while only its owner can edit or delete it. Deleting hides it from future choices, keeps the historical ID and displays old spending as General. Export all group expenses and payments oldest first to CSV with date, description, category, kind, currency and cost, then each present and relevant former member's paid-minus-owed, using major-unit decimals and safe spreadsheet escaping.

**Acceptance.** Put a custom category on an expense, delete the category and export the group's history. The expense persists, counts as General in charts, and the CSV still includes its cost and shares.

### F-016 Receive notifications or send a settlement reminder

**Supported** for Connected readable accounts, web and Android push where configured.

Set email and push separately for new or changed expenses, payments, group additions, reminders and approval requests. Enable Web Push in a secure browser (HTTPS or localhost); on iPhone and iPad first add the web app to the Home Screen. On Android, select an installed UnifiedPush distributor. Allow up to 25 devices per user, 20 registrations and five test requests per minute. A test waits up to 15 seconds and reports sent, failed and removed; it gives 409 when push is off or there are no devices. Sign-out removes the ending session’s registrations. Remove endpoints after 404 or 410 or after 25 consecutive other failures, counting an unanswered send after five seconds as a failure. Remind a connected person with a positive debt, by group or across all common expense scopes. A person with no debt in scope or a name-only placeholder cannot receive a reminder. The same recipient and scope permits one reminder in 24 hours, with at most three across scopes in that period. A reminder appears in both activity feeds. A rejected or opted-out channel sends no notification. Adding people and reminders share a hosted account budget of 20 requests per minute; inviting new addresses has a daily limit of 20.

**Acceptance.** Turn email reminders off on a debtor account. Send a first reminder and see the event with `emailed: false`. Repeat in the same scope within 24 hours and receive rate-limited.

## Receipts and Assistants

### F-017 Attach and protect receipt images

**Supported** for Connected readable accounts and local receipt workflows.

Attach a supported image (JPEG, PNG, WebP or HEIC), with hosted uploads up to 10 MB. Only the uploader can attach their unused receipt; anyone authorized to read its expense can download the image. Saving an edit can retain another uploader's already attached receipt. A receipt associated with a deleted expense remains available for restore. Unused uploads expire after one day. Hosted accounts may hold 50 unattached receipts or 200 MB, and upload 60 per hour.

**Acceptance.** Attach a receipt and confirm another group member can read it while an outsider sees 404. A different member cannot attach a receipt they did not upload to a new expense.

### F-018 Turn a receipt or prompt into an editable draft

**Supported** for Operator-configured AI for connected readable accounts.

Request a raw receipt scan or a draft from text, image or both. AI reads JPEG, PNG and WebP, and rejects HEIC. The provider receives the supplied inputs and eligible people by ID and display name, group and category context. Output is validated against authorized users and scope, with warnings for omitted or ambiguous matches. If the request names nobody, non-itemized group drafts use the active default split. Convert a foreign receipt at the day's configured rate line by line respecting each currency's exponent; round half away from zero. Missing rates fail explicitly. A draft saves only when a user reviews and submits it. Scans and drafts share a default budget of 30 per account per hour and at most eight concurrently per server.

**Acceptance.** Draft a foreign-currency receipt with one unknown name. See the rate and match warnings, review and save. A missing rate gives RATES_UNAVAILABLE without booking an expense.

### F-019 Connect an MCP client

**Supported** for Connected readable accounts and operator-enabled endpoints.

Create a read or read/write personal token after recent sign-in, choose expiry up to one year and copy it once. Use Streamable HTTP `/mcp` with a bearer header or the `fairshare-mcp` stdio program with the server origin and token. The HTTP endpoint, when enabled, limits requests to 300 per minute per client address; OAuth-only clients have no compatible flow. Tools read overview, groups, friends, expenses, activity and categories, or with write permission create expenses, record payments, send reminders and soft-delete an expense. Assistant expense split methods include Equal, Exact, Percent and Shares, with eligible group defaults. Admin, sessions and token management remain session-only.

**Acceptance.** Give an assistant a read token. It can report a shared group balance, cannot book a transaction and loses access when the token is revoked.

## Move Between Devices and Protect Books

### F-020 Sync and import local history

**Supported** for Connected readable accounts and local data owners.

Retry creation requests with a client UUID to get the existing object without duplicates, including the current edited or deleted state. A UUID conflict across accounts, groups or record kinds gives a generic conflict. A stale offline edit shows conflict and requires a fresh choice. An on-device import can atomically transfer people, categories, groups, expenses, payments and eligible comments without sending invite mail. Server accounts with the same email are mapped, name-only IDs remain placeholders, and group/expense references use the returned mapping. Reject conflicting duplicate people within one item's shares and comments falsely attributed to existing accounts. An import allows up to 1,000 people, 200 categories, 500 groups and 20,000 expenses, 16 MB, one concurrent per account, ten per account per hour and two simultaneous server-wide. Connected expense creation, update and payment writes share a 300 per minute budget per account; an offline queue waits and continues when the limit opens again. A bad record fails the full import; retry of a completed bundle is safe.

**Acceptance.** Import an offline ledger with current and former members, reconnect, and submit the same bundle again. No duplicate expense appears. Try an invalid item and verify its indexed error leaves all of that attempt unapplied.

### F-021 Turn optional end-to-end encryption on and off

**Supported** for Connected account owners with a compatible instance.

The current switch is off initially. Save a separate recovery key and unlock with the account passphrase or recovery key. Android stores opened keys in device storage and can retain encrypted data offline. Browsers keep opened records and keys in memory and ask for the passphrase after reload. Enabling uploads sealed records and files first, then drops permitted readable copies if the reviewed state is current. An active shared group or balance can block conversion. Turning it off requires no other member in an encrypted group and imports readable records before ending the vault. Interrupted transitions offer recovery controls. Every other device asks for consent before following a switch to readable mode. Device-only mode excludes hosted AI, MCP, server-side expense notifications, reminders, import of local books and sharing with readable accounts. Losing all unlock methods loses access.

**Acceptance.** Enable encryption, reload web and verify the records require unlocking. Turn encryption off elsewhere and see this browser confirm before using the readable version. Decline and verify it sends no changes in readable mode.

### F-022 Share and sync an encrypted group

**Supported** for Members of encrypted groups.

An encrypted invitation link embeds a code the recipient's app verifies. The recipient asks to join; a member compares their key code and sends an invitation that the recipient's device validates before accessing history. A former member requests access again before receiving a key. Removing someone rotates the group key for subsequent records; prior copies can remain with them. The last opened member cannot leave while only invited people remain. Devices sync at startup, after changes and every 30 seconds. Sync sends each record’s expected version, with zero for a new record. A successful write returns its new version and a stale record returns the current record in conflicts. Omitting the sealed body writes a tombstone. Merge group changes, otherwise choose the later change and honor deletion. The record metadata includes ID, version, revision, author, key ID and updated time. Sealed attachments are scoped to the space and limited to 11 MB. Group managers control links and removal of users without a key, and a member can end their own membership. Device records detect replayed older content and a known older server restore can trigger resending later changes. Accounts have at most 200 encrypted groups; spaces have at most 100,000 records and 2 GB, 512 KB per record, and 200 records per request.

**Acceptance.** Join a group on a second encrypted account through the code review. Remove the second account, add a new expense and verify the former member cannot read it.

## Approved Follow-up Outcomes

### F-023 Allow encrypted group participation without manual code comparison

**Required** for Encrypted group members and joiners.

Continue automatic checking of the invite link's embedded code. Let members approve or refuse a join without manually comparing a person's code and show the contact as uncompared. A group opens when its latest change came from an uncompared member. A changed member key leaves the group usable, surfaces a notice and clears the compared state. Manual comparison remains available and must reflect actual comparison. A separate strict preference is deferred until the applicable provider lifecycle changes.

**Acceptance.** Join without manually comparing, see the uncompared state, compare later and see that reflected. Replace a member key and see a notice while retaining access to the group.

### F-024 Name the encryption setting and offer a new-account default

**Required** for Connected accounts and server operators.

Name the setting Enable End-to-End Encryption and describe that the server can open data while off and only devices can open it while on. The default remains off unless the administrator configures private enrollment for new accounts. On private enrollment, every participating client must present the recovery key and wait for confirmation before creating the first vault or writing records. The provider migration for the server default is blocked on the deliberately deferred encryption redesign.

**Acceptance.** Leave the setting off on one installation and sign in to a new account with normal access. Enable the new-account default on a compatible installation and verify that dismissing the recovery step creates no vault or first record.

## Open Questions

- Which real email and push providers, Android devices, hosted reverse proxies and registries have completed release acceptance?
- The existing parity study records payment links as an idea. The repository owner deferred encrypting all accounts and merging the two settlement engines. The approved scope remains the current optional encryption plus F-023 and F-024.
- Does the target release need a standalone local archive restore contract beyond the observed local history and connected import? Which current client file formats must be retained?
