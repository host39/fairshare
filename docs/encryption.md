# End-to-End Encryption

Someone can encrypt their account so that only their own devices, and the people in their groups, can read their expenses. The server keeps what it cannot read. Why it works this way is in [ADR-012](adr/012-end-to-end-encryption.md), the routes are in the [API contract](API.md#encrypted-accounts).

It is off until the person turns it on in **Account**, under **End-to-end encryption**.

## Keys

All cryptography and every key come from [RSAuth](https://github.com/atb00ker/rsauth/blob/main/docs/integration.md#14-encrypting-application-data).

| Key | What it opens | Who has it |
| --- | --- | --- |
| The account's key | The person's own records: their categories, people and expenses outside groups | Their devices. The server keeps it wrapped with a passphrase and a recovery key |
| A group's key | The group's records and receipts | The devices of its members |

Nobody can recover an account after its passphrase and recovery key are both lost.

A phone keeps the account's key in its secret store (the Android Keystore) and an encrypted copy of the records, so it also works offline. A browser has no such place: the key and the records stay in memory, and the person enters the passphrase after each reload.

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

The people of the account's groups become names, also those who had an account. Someone who joins later can take over one of these names, with its expenses.

An app that is closed in the middle leaves a vault without a switch. The account is still readable then, and the Encryption screen offers to finish or to start over.

Turning it off goes the other way with `POST /encryption/off`, and the vault is deleted last. It is refused while someone else is in an encrypted group of the account.

Deleting the vault takes a statement that the account's key signs and that cannot be taken back. So the device first asks the server whether it would accept it (`GET /api/auth/vault/disable`), and signs nothing when it would not. The account is readable then with a vault left over, as after an interrupted switch: the Encryption screen offers to encrypt the account again with the same passphrase, or to delete the vault.

Every other device of the account asks the person once whether they turned encryption off. It sends nothing until they say so, and then deletes its key and its copy.

## Groups

Every member manages the group, as in groups that are not encrypted.

1. A member makes a link. The part after its `#`, which browsers do not send to the server, holds the code of the member's key. The app of whoever opens the link compares it with the key the server gives out, and then asks to join.
2. The two compare the code of the new person's key, in person or on a call. This is what stops a dishonest server from handing out a key of its own.
3. The member's device gives the new member the group's key, as an invitation. The new member's device checks it, accepts, and can then read the group's history. Until then the server gives it nothing.

Whoever leaves a group or refuses an invitation can only be let in again after they ask again with a link. The settings of the group show the others who left without telling them, so they can remove them. The last member who opened a group cannot leave it while the others are only invited.

Removing someone, or their leaving, gives the group a new key. They keep what they already read, and the server refuses to give them anything else.

## Syncing

Each device keeps the last version it had from the server next to its own. It sends what differs, and the server refuses a record that changed in between. The device then merges the two and tries again: for a group both changes stay, for anything else the later one, and a deletion always wins. The app syncs on start, after each change and every 30 seconds.

## A Server That Lies

- **It says that the account is not encrypted, or names another account.** The device remembers which accounts are encrypted, by id and email address and also after signing out. The account has to be the one whose email address the person typed. A link from an email does not say that, so a device with an encrypted account asks for the code instead when the link leads to a readable one. The app then asks the person and sends nothing until they answer.
- **It shows a proof that encryption was turned off.** The proof is real, but the server can have kept it from a time when it refused to turn encryption off. So the app asks here too, and the person's own answer is the only thing that ends encryption on a device. If they say no, the account stays encrypted, and changes wait on the device until the server shows the vault again.
- **It sends an old copy of a record as a new one.** Each change is counted inside the encryption, and a device takes only a higher count than it has.
- **It sends a record from someone who was removed.** Once a device has read everything up to a group's new key, it refuses records under earlier ones.
- **It was restored from a backup.** The device sees that the server went back, and sends its own later changes again.

## Limits

- A server can hold records back or say that they were deleted. A deletion carries no proof.
- A device that signs in for the first time has nothing to compare with. It takes the state the server shows it, also an old one, and records under a group's earlier keys.
- A device cannot tell a restored server when its keys changed after the backup. It then reports keys that do not check out.
- Someone who was removed from a group, together with the server, could replace the picture of a receipt from their time in it.
- Members trust each other's devices. A changed app could write a comment in another member's name, and only the server's record of who wrote it would tell.
- Expenses of groups that the person left before turning encryption on stay with those groups.
- Deleted expenses do not come back when encryption is turned off.
- The account's key cannot be replaced. After losing an unlocked device, turn encryption off and on again.
- A group's only member with an account cannot leave it, because nobody could open it any more. They can archive or delete it.

## What Is Not Available

- Emails, push messages and reminders about expenses.
- Receipt reading and drafts with AI.
- Assistants (MCP) and access tokens.
- Sharing with people whose account is not encrypted.
- Uploading data from on-device mode into an encrypted account.
