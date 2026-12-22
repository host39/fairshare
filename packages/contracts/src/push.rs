//! Devices that get Web Push messages.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// The keys a push subscription comes with, in base64url.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PushKeys {
    pub p256dh: String,
    pub auth: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PushDeviceInput {
    pub endpoint: String,
    pub keys: PushKeys,
    /// `web` or `unifiedpush`.
    #[serde(default)]
    pub platform: String,
    /// Guessed from the browser when empty.
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PushDeviceResponse {
    pub id: Uuid,
    pub platform: String,
    pub label: String,
    pub endpoint: String,
    pub created_at: String,
    pub last_success_at: Option<String>,
    /// Messages in a row that did not arrive.
    pub failures: u32,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PushTestResponse {
    pub sent: usize,
    pub failed: usize,
    /// Devices the push service no longer knows.
    pub removed: usize,
}
