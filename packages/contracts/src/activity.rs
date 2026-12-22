//! What happened, newest first.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::people::UserResponse;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActivityResponse {
    pub id: Uuid,
    pub kind: String,
    pub actor: UserResponse,
    pub group_id: Option<Uuid>,
    pub expense_id: Option<Uuid>,
    /// A sentence to show.
    pub summary: String,
    /// Details by kind.
    #[schema(value_type = Object)]
    pub data: BTreeMap<String, Value>,
    pub created_at: String,
}
