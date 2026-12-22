//! Groups, their balances and their invite links.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::balances::{Balance, Debt};
use crate::friends::Invitee;
use crate::people::UserResponse;

/// How new expenses in a group are split unless someone changes it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DefaultSplit {
    /// `equal`, `percent` or `shares`.
    pub method: String,
    /// Decimal text by member.
    #[serde(default)]
    pub values: BTreeMap<Uuid, String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupResponse {
    pub id: Uuid,
    pub name: String,
    /// `home`, `trip`, `couple` or `other`.
    pub kind: String,
    pub default_currency: String,
    pub simplify_debts: bool,
    pub emoji: String,
    pub color: String,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    pub members: Vec<UserResponse>,
    /// Your balance in the group.
    pub balances: Vec<Balance>,
    pub default_split: Option<DefaultSplit>,
}

/// A missing field stays as it is, or takes its default in a new group.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simplify_debts: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    /// `null` clears it.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<DefaultSplit>)]
    pub default_split: Option<Option<DefaultSplit>>,
}

/// Tells `null` (`Some(None)`) from a missing field (`None`, through `serde(default)`).
fn present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<DefaultSplit>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupCreate {
    /// Chosen by the client, so a retry does not add it twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    #[serde(flatten)]
    pub group: GroupPatch,
    #[serde(default)]
    pub members: Vec<Invitee>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberBalance {
    pub user_id: Uuid,
    pub balances: Vec<Balance>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupBalances {
    /// Every member, and former members whose balance is still open.
    pub members: Vec<MemberBalance>,
    /// The payments that settle the group.
    pub debts: Vec<Debt>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InviteResponse {
    pub id: Uuid,
    /// Only in the answer that creates the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Only in the answer that creates the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub created_by: Uuid,
    pub expires_at: String,
    pub created_at: String,
}

/// What an invite link shows before anyone signs in.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct InvitePreview {
    pub group_name: String,
    pub emoji: String,
    pub color: String,
    pub member_count: u32,
    pub invited_by: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn tells_a_cleared_split_from_a_missing_one() {
        let read = |value| serde_json::from_value::<GroupPatch>(value).expect("reads");
        assert_eq!(read(json!({})).default_split, None);
        assert_eq!(
            read(json!({ "defaultSplit": null })).default_split,
            Some(None)
        );
        let set = read(json!({ "defaultSplit": { "method": "equal" } }));
        assert_eq!(
            set.default_split.flatten().map(|split| split.method),
            Some("equal".to_owned())
        );
        assert_eq!(
            serde_json::to_value(GroupPatch::default()).expect("writes"),
            json!({})
        );
    }
}
