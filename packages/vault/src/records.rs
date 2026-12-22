//! Records and files, sealed with the account's key or a group's.

use rsauth::vault::{Envelope, Group, GroupExport, Keys, VaultError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::error::Failure;
use crate::random::system;

const RECORD: &str = "fairshare/record/v1";
const FILE: &str = "fairshare/file/v1";
/// What a record is stays inside the seal, so the server cannot tell an expense from a comment.
const KIND: &str = "record";

/// Whose key: the account's, or a group's with its earlier ones.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Holder {
    Keys(Zeroizing<String>),
    Group(Box<GroupExport>),
}

enum Ring {
    Own(Keys),
    Shared(Box<Group>),
}

impl Ring {
    fn new(holder: Holder) -> Result<Self, VaultError> {
        Ok(match holder {
            Holder::Keys(text) => Self::Own(Keys::import(&text)?),
            Holder::Group(export) => Self::Shared(Box::new(Group::import(*export)?)),
        })
    }

    fn current(&self) -> &Keys {
        match self {
            Self::Own(keys) => keys,
            Self::Shared(group) => group.keys(),
        }
    }

    /// The key `kid`, which may be an earlier one of a group.
    fn key(&self, kid: &str) -> Result<Keys, VaultError> {
        match self {
            Self::Shared(group) => group.key(kid),
            Self::Own(keys) if keys.kid().to_string() == kid => Keys::import(&keys.export()),
            Self::Own(_) => Err(VaultError::OtherKey),
        }
    }
}

#[derive(Deserialize)]
pub struct Plain {
    id: String,
    value: Value,
}

#[derive(Deserialize)]
pub struct Seal {
    holder: Holder,
    records: Vec<Plain>,
}

#[derive(Deserialize, Serialize)]
pub struct Sealed {
    id: String,
    kid: String,
    sealed: String,
}

pub fn seal(input: Seal) -> Result<Vec<Sealed>, Failure> {
    let ring = Ring::new(input.holder)?;
    let sealed = input.records.into_iter().map(|Plain { id, value }| {
        let keys = ring.current();
        let Envelope { kid, sealed } = keys.seal_value(&mut system, RECORD, KIND, &id, &value)?;
        Ok(Sealed { id, kid, sealed })
    });
    sealed.collect()
}

#[derive(Deserialize)]
pub struct Open {
    holder: Holder,
    records: Vec<Sealed>,
}

/// Opens each record by itself, so a damaged one does not hide the others: `{ id, value }`, or
/// `{ id, error }` with the error's name.
pub fn open(input: Open) -> Result<Vec<Value>, Failure> {
    let ring = Ring::new(input.holder)?;
    let opened = input.records.into_iter().map(|record| {
        let Sealed { id, kid, sealed } = record;
        let value = ring.key(&kid).and_then(|keys| {
            keys.open_value::<Value>(RECORD, KIND, &id, &Envelope { kid, sealed })
        });
        match value {
            Ok(value) => json!({ "id": id, "value": value }),
            Err(error) => json!({ "id": id, "error": Failure::from(error) }),
        }
    });
    Ok(opened.collect())
}

#[derive(Deserialize)]
pub struct FileInput {
    holder: Holder,
    id: String,
    /// The key it was sealed with, to open it.
    kid: Option<String>,
}

pub fn seal_file(input: FileInput, data: &[u8]) -> Result<(Value, Vec<u8>), Failure> {
    let ring = Ring::new(input.holder)?;
    let keys = ring.current();
    let sealed = keys.seal_file(&mut system, FILE, &input.id, data)?;
    Ok((json!({ "kid": keys.kid().to_string() }), sealed))
}

pub fn open_file(input: FileInput, data: &[u8]) -> Result<(Value, Vec<u8>), Failure> {
    let ring = Ring::new(input.holder)?;
    let kid = input
        .kid
        .unwrap_or_else(|| ring.current().kid().to_string());
    let opened = ring.key(&kid)?.open_file(FILE, &input.id, data)?;
    Ok((Value::Null, opened.to_vec()))
}
