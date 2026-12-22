//! Friends: the people you share expenses with.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::balances::Balance;
use crate::people::UserResponse;

/// Someone to add: by email address, or by name only.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Invitee {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FriendInvite {
    pub email: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FriendResponse {
    pub user: UserResponse,
    pub balances: Vec<Balance>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FriendGroup {
    pub group_id: Uuid,
    pub group_name: String,
    pub balances: Vec<Balance>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FriendDetailResponse {
    #[serde(flatten)]
    pub friend: FriendResponse,
    /// The groups you share, with the balance in each.
    pub groups: Vec<FriendGroup>,
    /// The balance outside groups.
    pub non_group: Vec<Balance>,
}
