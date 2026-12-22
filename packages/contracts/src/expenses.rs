//! Expenses, payments, comments and reminders.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::balances::Balance;
use crate::people::UserResponse;

/// One person's part of an expense.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub user_id: Uuid,
    pub paid: i64,
    pub owed: i64,
    /// What was typed for them (a percentage, a number of shares, an adjustment), as decimal text.
    pub value: Option<String>,
}

/// A line of an itemized expense, shared evenly by the people on it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub name: String,
    pub amount: i64,
    pub user_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseResponse {
    pub id: Uuid,
    pub group_id: Option<Uuid>,
    /// `expense` or `payment`.
    pub kind: String,
    pub description: String,
    pub category: String,
    pub currency: String,
    pub total: i64,
    pub date: String,
    pub notes: String,
    /// `equal`, `exact`, `percent`, `shares`, `adjustment` or `itemized`.
    pub split_method: String,
    pub shares: Vec<Share>,
    pub items: Vec<Item>,
    pub tax: i64,
    pub tip: i64,
    pub receipt_id: Option<Uuid>,
    /// `none`, `weekly`, `biweekly`, `monthly` or `yearly`.
    pub recurrence: String,
    pub next_date: Option<String>,
    /// The day of the month a series falls on, also after a month that was too short for it.
    pub anchor_day: Option<i8>,
    pub created_by: Uuid,
    pub updated_by: Uuid,
    pub created_at: String,
    /// To the microsecond: send it back with an edit so that nobody's change is lost.
    pub updated_at: String,
    pub deleted: bool,
    pub comment_count: u32,
    /// What you paid minus what you owe.
    pub my_balance: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Payer {
    pub user_id: Uuid,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    pub user_id: Uuid,
    /// Decimal text: an amount in the major unit, a percentage or a number of shares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExpenseInput {
    /// Chosen by the client, so a retry does not add it twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<Uuid>,
    pub description: String,
    pub currency: String,
    pub total: i64,
    /// Today when empty.
    #[serde(default)]
    pub date: String,
    /// `general` when empty.
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub notes: String,
    /// `equal` when empty.
    #[serde(default)]
    pub split_method: String,
    pub payers: Vec<Payer>,
    #[serde(default)]
    pub splits: Vec<Split>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub tax: i64,
    #[serde(default)]
    pub tip: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt_id: Option<Uuid>,
    /// `none` when empty.
    #[serde(default)]
    pub recurrence: String,
    /// The `updatedAt` an edit started from. The edit answers `409` when the expense changed since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PaymentInput {
    /// Chosen by the client, so a retry does not add it twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<Uuid>,
    pub from_user_id: Uuid,
    pub to_user_id: Uuid,
    pub amount: i64,
    pub currency: String,
    /// Today when empty.
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommentInput {
    pub body: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommentResponse {
    pub id: Uuid,
    pub expense_id: Uuid,
    pub user: UserResponse,
    pub body: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReminderInput {
    pub user_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReminderResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub group_id: Option<Uuid>,
    /// What they owe you.
    pub balances: Vec<Balance>,
    pub emailed: bool,
    pub sent_at: String,
}
