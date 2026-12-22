//! Receipts, and what the AI provider reads from them or from a sentence.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::expenses::{Item, Payer};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptResponse {
    pub id: Uuid,
    pub content_type: String,
    pub size: u64,
    pub created_at: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanInput {
    /// What the amounts are probably in. Your own currency when empty.
    #[serde(default)]
    pub currency: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanItem {
    pub name: String,
    pub quantity: u32,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScanResponse {
    pub merchant: String,
    pub date: Option<String>,
    pub currency: String,
    pub items: Vec<ScanItem>,
    pub subtotal: i64,
    pub tax: i64,
    pub tip: i64,
    pub total: i64,
    pub category: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftInput {
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftSplit {
    pub user_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// A suggestion to check and save with `POST /expenses`. Nothing is stored.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftResponse {
    pub group_id: Option<Uuid>,
    pub receipt_id: Option<Uuid>,
    pub description: String,
    pub currency: String,
    pub total: i64,
    pub date: String,
    pub category: String,
    pub split_method: String,
    pub payers: Vec<Payer>,
    pub splits: Vec<DraftSplit>,
    pub items: Vec<Item>,
    pub tax: i64,
    pub tip: i64,
    /// What to check before saving.
    pub warnings: Vec<String>,
}
