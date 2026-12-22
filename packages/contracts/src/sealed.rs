//! Encrypted accounts: records, files and groups that only their people's devices can read.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::transfer::ImportInput;

/// Whether the account is encrypted, and whether it can be.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EncryptionResponse {
    pub encrypted: bool,
    /// Names what the account can read now, to send back with the switch.
    pub state: String,
    /// People with an account who are in one of your groups, or not settled with you. The switch
    /// is refused while there are any.
    pub blockers: Vec<EncryptionBlocker>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EncryptionBlocker {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EncryptionInput {
    /// The `state` read before anything was encrypted.
    pub state: String,
}

/// Everything an encrypted account holds, readable again.
pub type DecryptionInput = ImportInput;

/// The encrypted records that share one key.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpaceResponse {
    /// Your account's id for your own space, else the id of the group that shares the key.
    pub id: Uuid,
    /// Whether it is yours alone.
    pub personal: bool,
    /// The number of the latest change.
    pub revision: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpaceInput {
    /// The id of a group you just made at `/api/auth/sharing/groups`.
    pub id: Uuid,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedRecord {
    pub id: Uuid,
    /// Counts the changes of this record. Send it back with the next one.
    pub version: i64,
    /// Where it is in the space's changes.
    pub revision: i64,
    /// The account that wrote it. Missing once that account is gone.
    pub author: Option<Uuid>,
    pub kid: String,
    /// Missing once it is deleted.
    pub sealed: Option<String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedPage {
    /// In the order they changed.
    pub records: Vec<SealedRecord>,
    /// Whether more follow the last one.
    pub more: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedWrite {
    pub id: Uuid,
    /// The version the change was made to, 0 for a new record.
    #[serde(default)]
    pub version: i64,
    /// The key it is encrypted with.
    #[serde(default)]
    pub kid: String,
    /// Leave it out to delete the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedWrites {
    pub records: Vec<SealedWrite>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedSaved {
    pub id: Uuid,
    pub version: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SealedOutcome {
    pub saved: Vec<SealedSaved>,
    /// The records that changed meanwhile, as they are now. Your changes to them were not saved.
    pub conflicts: Vec<SealedRecord>,
}

/// Someone who made or joined an encrypted group, or asked to. Whoever is not in the group's key
/// (`/api/auth/sharing/groups`) is waiting.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpaceMember {
    /// Their account's id, which encrypted groups know people by.
    pub id: Uuid,
    pub name: String,
    pub email: Option<String>,
    pub avatar_color: String,
    pub joined_at: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpaceInvite {
    /// Shown once.
    pub token: String,
    pub expires_at: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpaceJoinInput {
    pub token: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpaceJoinResponse {
    pub space: SpaceResponse,
    /// The account that made the link. Check its key against the code in the link.
    pub inviter_id: Uuid,
    pub inviter_name: String,
}
