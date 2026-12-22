//! Who may join, and people who asked.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::people::MeResponse;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct JoinInput {
    /// The token of an invite link that brought the person here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum JoinStatus {
    /// The account may use the app.
    Joined,
    /// An administrator or manager has to approve it first.
    Waiting,
    /// An administrator or manager declined it.
    Declined,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct JoinResponse {
    pub status: JoinStatus,
    /// Your profile, once joined.
    pub me: Option<MeResponse>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignupSettingsResponse {
    /// `open`, `invite`, `approval` or `closed`.
    pub mode: String,
    /// Email addresses and `@domains` that may always join.
    pub allowed: Vec<String>,
    /// Missing while the settings come from the environment.
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignupSettingsInput {
    pub mode: String,
    #[serde(default)]
    pub allowed: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct JoinRequestResponse {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    /// `pending`, `approved` or `declined`.
    pub status: String,
    pub requested_at: String,
    pub decided_at: Option<String>,
}
