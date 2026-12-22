//! Spending over time.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CategoryAmount {
    pub category: String,
    pub name: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MonthAmount {
    /// `YYYY-MM`.
    pub month: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberSpend {
    pub user_id: Uuid,
    pub paid: i64,
    pub owed: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatsResponse {
    pub currency: String,
    pub total_spent: i64,
    pub by_category: Vec<CategoryAmount>,
    pub by_month: Vec<MonthAmount>,
    /// Empty without a group.
    pub by_member: Vec<MemberSpend>,
}
