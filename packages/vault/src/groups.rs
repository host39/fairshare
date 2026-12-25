//! The account's sharing key and trust at `/api/auth/sharing`, and the keys of its groups.

use rsauth::vault::{
    Familiarity, Group, GroupChange, GroupExport, GroupState, Identity, Keys, PublicKey,
    SaveSharing, Seat, Sharing, Trust, new_id,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::Failure;
use crate::random::system;

#[derive(Deserialize)]
pub struct NewSharing {
    account: String,
    keys: Zeroizing<String>,
}

#[derive(Serialize)]
pub struct NewIdentity {
    identity: Zeroizing<String>,
    trust: Trust,
    /// The body of `PUT /api/auth/sharing`.
    body: SaveSharing,
}

/// Makes the account's sharing key.
pub fn create_sharing(input: NewSharing) -> Result<NewIdentity, Failure> {
    let identity = Identity::generate(&mut system, &input.account)?;
    let trust = Trust::new();
    let body = identity.save(&mut system, &Keys::import(&input.keys)?, &trust, 0)?;
    Ok(NewIdentity {
        identity: identity.export(),
        trust,
        body,
    })
}

#[derive(Deserialize)]
pub struct OpenSharing {
    sharing: Sharing,
    keys: Zeroizing<String>,
    account: String,
    /// The highest revision this device saw, 0 for none.
    seen: i64,
}

#[derive(Serialize)]
pub struct Opened {
    identity: Zeroizing<String>,
    trust: Trust,
}

pub fn open_sharing(input: OpenSharing) -> Result<Opened, Failure> {
    let keys = Keys::import(&input.keys)?;
    let (identity, trust) = input.sharing.open(&keys, &input.account, input.seen)?;
    Ok(Opened {
        identity: identity.export(),
        trust,
    })
}

#[derive(Deserialize)]
pub struct Save {
    identity: Zeroizing<String>,
    keys: Zeroizing<String>,
    trust: Trust,
    revision: i64,
}

/// The body of `PUT /api/auth/sharing` after `trust` changed.
pub fn save_sharing(input: Save) -> Result<SaveSharing, Failure> {
    let identity = Identity::import(&input.identity)?;
    let keys = Keys::import(&input.keys)?;
    Ok(identity.save(&mut system, &keys, &input.trust, input.revision)?)
}

#[derive(Deserialize)]
pub struct Whose {
    /// The device's own key, when `key` is left out.
    identity: Option<Zeroizing<String>>,
    trust: Option<Trust>,
    account: String,
    key: Option<PublicKey>,
}

#[derive(Serialize)]
pub struct Code {
    /// Six groups of five digits, for two people to compare.
    code: String,
    known: Option<&'static str>,
}

/// The code of someone's key, and what `trust` knows about it.
pub fn code(input: Whose) -> Result<Code, Failure> {
    let key = match (input.key, input.identity) {
        (Some(key), _) => key,
        (None, Some(own)) => Identity::import(&own)?.public(),
        (None, None) => return Err(Failure::invalid("whose key?")),
    };
    let known = input.trust.map(|trust| {
        Ok::<_, Failure>(match trust.familiarity(&input.account, &key)? {
            Familiarity::New => "new",
            Familiarity::Accepted => "accepted",
            Familiarity::Verified => "verified",
            Familiarity::Changed => "changed",
        })
    });
    Ok(Code {
        code: key.code(&input.account)?,
        known: known.transpose()?,
    })
}

#[derive(Deserialize)]
pub struct Accept {
    trust: Trust,
    account: String,
    key: PublicKey,
}

/// `trust` once the person compared `key`'s code.
pub fn accept(mut input: Accept) -> Result<Trust, Failure> {
    input.trust.accept(&input.account, &input.key, true)?;
    Ok(input.trust)
}

#[derive(Deserialize)]
pub struct NewGroup {
    identity: Zeroizing<String>,
    keys: Zeroizing<String>,
    trust: Trust,
}

#[derive(Serialize)]
pub struct Changed {
    group: GroupExport,
    /// What to send to `/api/auth/sharing/groups`.
    change: GroupChange,
    trust: Trust,
}

/// A group with only this account in it, as its manager.
pub fn create(mut input: NewGroup) -> Result<Changed, Failure> {
    let identity = Identity::import(&input.identity)?;
    let keys = Keys::import(&input.keys)?;
    let me = Seat {
        account: identity.account().to_owned(),
        key: identity.public(),
        manager: true,
    };
    let id = new_id(&mut system);
    let (group, change) =
        identity.create_group(&mut system, &keys, &mut input.trust, &id, &[me])?;
    Ok(Changed {
        group: group.export(),
        change,
        trust: input.trust,
    })
}

#[derive(Deserialize)]
pub struct OpenGroup {
    identity: Zeroizing<String>,
    trust: Trust,
    id: String,
    state: GroupState,
}

#[derive(Serialize)]
pub struct OpenedGroup {
    group: GroupExport,
    trust: Trust,
    /// Members who left or are gone. A manager changes the group without them.
    departed: Vec<String>,
}

pub fn open(mut input: OpenGroup) -> Result<OpenedGroup, Failure> {
    let identity = Identity::import(&input.identity)?;
    let group = identity.open_group(&mut input.trust, &input.id, &input.state)?;
    Ok(OpenedGroup {
        departed: group.departed().into_iter().map(str::to_owned).collect(),
        group: group.export(),
        trust: input.trust,
    })
}

#[derive(Deserialize)]
pub struct Regroup {
    group: GroupExport,
    identity: Zeroizing<String>,
    keys: Zeroizing<String>,
    trust: Trust,
    /// Everyone in it from now on. Leaving someone out makes a new key.
    seats: Vec<Seat>,
}

pub fn change(mut input: Regroup) -> Result<Changed, Failure> {
    let identity = Identity::import(&input.identity)?;
    let (group, change) = Group::import(input.group)?.change(
        &mut system,
        &identity,
        &Keys::import(&input.keys)?,
        &mut input.trust,
        &input.seats,
        false,
    )?;
    Ok(Changed {
        group: group.export(),
        change,
        trust: input.trust,
    })
}
