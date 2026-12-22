//! What the server offers: its settings, currencies and categories.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Currency {
    pub code: String,
    pub name: String,
    pub symbol: String,
    /// How many decimal places the minor unit has.
    pub exponent: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryResponse {
    pub id: String,
    pub name: String,
    pub group: String,
    /// A Material icon name.
    pub icon: String,
}

/// A built-in category, or one a person made.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryEntry {
    #[serde(flatten)]
    pub category: CategoryResponse,
    pub custom: bool,
    /// Whether you made it, so you may change it.
    pub mine: bool,
}

/// A missing field stays as it is, or takes its default in a new category.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInput {
    /// Chosen by the client, so a retry does not add it twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// What an app needs before anyone signs in.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfigResponse {
    pub app_name: String,
    pub ai_enabled: bool,
    /// `open`, `invite`, `approval` or `closed`.
    pub signup_mode: String,
    pub currencies: Vec<Currency>,
    pub categories: Vec<CategoryResponse>,
    pub push_enabled: bool,
    /// What a browser subscribes to push with. Missing while push is off.
    pub vapid_public_key: Option<String>,
    pub gravatar_enabled: bool,
}
