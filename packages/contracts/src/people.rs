//! People: who you share with, and your own profile.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Someone as other people see them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserResponse {
    pub id: Uuid,
    /// Missing for someone added by name only.
    pub email: Option<String>,
    pub name: String,
    pub default_currency: String,
    pub avatar_color: String,
    /// Their Gravatar picture, when they and the server allow one.
    pub avatar_url: Option<String>,
    /// `active` has an account, `invited` has an email address only, `placeholder` a name only.
    pub status: String,
}

/// Which messages someone gets on one channel.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Switches {
    pub expense_added: bool,
    pub expense_updated: bool,
    pub payment_received: bool,
    pub added_to_group: bool,
    pub reminders: bool,
    /// Someone asked to join. Only administrators and managers get these.
    pub approvals: bool,
}

/// The email switches, and the push switches under `push`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Notifications {
    #[serde(flatten)]
    pub email: Switches,
    pub push: Switches,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SwitchesPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expense_added: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expense_updated: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_received: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_to_group: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approvals: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsPatch {
    #[serde(flatten)]
    pub email: SwitchesPatch,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<SwitchesPatch>,
}

/// Your own profile. The account behind it (role, sessions, tokens) is at `/api/auth`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MeResponse {
    #[serde(flatten)]
    pub user: UserResponse,
    pub timezone: String,
    pub notifications: Notifications,
    /// Whether your Gravatar picture may be used.
    pub gravatar: bool,
    /// `administrator`, `manager` or `user`.
    pub role: String,
    /// The account behind the person, which encrypted groups know them by.
    pub account_id: Uuid,
    /// Whether expenses are kept encrypted (`/api/v1/sealed`). The routes for readable ones are
    /// then refused.
    pub encrypted: bool,
}

/// A missing field stays as it is.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MePatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravatar: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications: Option<NotificationsPatch>,
}
