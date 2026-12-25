//! The account's key and its vault at `/api/auth/vault`.

use rsauth::vault::{
    Change, Disable, Header, Keys, NewVault, RecoveryKey, RetiredKey, Secret, Slot, SlotKind,
    Standing, VaultError, new_id,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::Failure;
use crate::random::system;

const PASSPHRASE: &str = "Passphrase";
const RECOVERY: &str = "Recovery key";

fn passphrase_slot(keys: &Keys, id: &str, passphrase: &str) -> Result<Slot, VaultError> {
    keys.passphrase(&mut system, id, PASSPHRASE, passphrase)
}

fn recovery_slot(keys: &Keys, recovery: &RecoveryKey) -> Result<Slot, VaultError> {
    keys.recovery(&mut system, &new_id(&mut system), RECOVERY, recovery)
}

#[derive(Deserialize)]
pub struct Create {
    passphrase: Zeroizing<String>,
    /// The first epoch, above every one the account had before.
    start: i64,
}

#[derive(Serialize)]
pub struct Created {
    vault: NewVault,
    keys: Zeroizing<String>,
    /// Shown once.
    recovery: String,
}

pub fn create(input: Create) -> Result<Created, Failure> {
    let keys = Keys::generate(&mut system);
    let recovery = RecoveryKey::generate(&mut system);
    let slots = vec![
        passphrase_slot(&keys, &new_id(&mut system), &input.passphrase)?,
        recovery_slot(&keys, &recovery)?,
    ];
    Ok(Created {
        vault: keys.create(slots, input.start)?,
        keys: keys.export(),
        recovery: recovery.format(),
    })
}

#[derive(Deserialize)]
pub struct Unlock {
    header: Header,
    passphrase: Option<Zeroizing<String>>,
    recovery: Option<Zeroizing<String>>,
    /// The highest epoch this device saw.
    seen: Option<i64>,
}

#[derive(Serialize)]
pub struct Unlocked {
    keys: Zeroizing<String>,
    /// The slot that opened, to record its use.
    slot: String,
}

pub fn unlock(input: Unlock) -> Result<Unlocked, Failure> {
    let recovery = input.recovery.map(|text| RecoveryKey::parse(&text));
    let recovery = recovery.transpose()?;
    let (kind, secret) = match (&input.passphrase, &recovery) {
        (Some(passphrase), None) => (SlotKind::Passphrase, Secret::Passphrase(passphrase)),
        (None, Some(key)) => (SlotKind::RecoveryKey, Secret::RecoveryKey(key)),
        _ => {
            return Err(Failure::invalid(
                "a passphrase or a recovery key opens a vault",
            ));
        }
    };
    let mut slots = input.header.slots.iter().filter(|slot| slot.kind == kind);
    let mut result = Err(VaultError::MissingSlot);
    // There can be several recovery keys.
    while matches!(
        result,
        Err(VaultError::MissingSlot | VaultError::WrongSecret)
    ) {
        let Some(slot) = slots.next() else { break };
        result = rsauth::vault::unlock(&input.header, &slot.id, &secret, input.seen).map(|keys| {
            Unlocked {
                keys: keys.export(),
                slot: slot.id.clone(),
            }
        });
    }
    Ok(result?)
}

#[derive(Deserialize)]
pub struct Read {
    keys: Option<Zeroizing<String>>,
    /// The highest epoch this device saw, 0 for none.
    seen: i64,
    /// Nothing when the account has no vault.
    header: Option<Header>,
    #[serde(default)]
    retired: Vec<RetiredKey>,
}

/// What the vault the device just read means for it. Any error means it must send nothing, also
/// `Ended`: the key signed that encryption is off, but a server can have refused that and kept the
/// proof, so only the person can say whether it is so. The device that turns encryption off forgets
/// its key and never asks here.
pub fn standing(input: Read) -> Result<&'static str, Failure> {
    let keys = input.keys.map(|text| Keys::import(&text)).transpose()?;
    let standing = rsauth::vault::standing(
        keys.as_ref(),
        input.seen,
        input.header.as_ref(),
        &input.retired,
        false,
    )?;
    match standing {
        Standing::Off | Standing::Ended => Err(Failure::ended()),
        Standing::Locked => Ok("locked"),
        Standing::Unlocked => Ok("unlocked"),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    header: Header,
    keys: Zeroizing<String>,
    seen: Option<i64>,
    /// Takes the place of the passphrase.
    passphrase: Option<Zeroizing<String>>,
    /// Makes a recovery key that takes the place of all others.
    #[serde(default)]
    renew_recovery: bool,
}

#[derive(Serialize)]
pub struct Edited {
    /// The body of `PATCH /api/auth/vault`.
    change: Change,
    epoch: i64,
    recovery: Option<String>,
}

pub fn change(input: Edit) -> Result<Edited, Failure> {
    let keys = Keys::import(&input.keys)?;
    let slots = &input.header.slots;
    let mut changes = keys.change(&input.header, input.seen);
    if let Some(passphrase) = &input.passphrase {
        let known = slots.iter().find(|slot| slot.kind == SlotKind::Passphrase);
        changes = match known {
            Some(slot) => changes.replace(passphrase_slot(&keys, &slot.id, passphrase)?),
            None => changes.insert(passphrase_slot(&keys, &new_id(&mut system), passphrase)?),
        };
    }
    let mut shown = None;
    if input.renew_recovery {
        let recovery = RecoveryKey::generate(&mut system);
        changes = changes.insert(recovery_slot(&keys, &recovery)?);
        for slot in slots
            .iter()
            .filter(|slot| slot.kind == SlotKind::RecoveryKey)
        {
            changes = changes.remove(slot.id.clone());
        }
        shown = Some(recovery.format());
    }
    let (change, header) = changes.finish()?;
    Ok(Edited {
        change,
        epoch: header.epoch,
        recovery: shown,
    })
}

#[derive(Deserialize)]
pub struct TurnOff {
    header: Header,
    keys: Zeroizing<String>,
    seen: Option<i64>,
}

/// The body of `POST /api/auth/vault/disable`.
pub fn disable(input: TurnOff) -> Result<Disable, Failure> {
    Ok(Keys::import(&input.keys)?.disable(&input.header, input.seen)?)
}
