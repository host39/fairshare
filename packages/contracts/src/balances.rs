//! Who owes whom.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// An amount in minor units of its currency. Positive is owed to you.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub currency: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Debt {
    pub from: Uuid,
    pub to: Uuid,
    pub currency: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MyBalances {
    /// What you are owed minus what you owe.
    pub balances: Vec<Balance>,
    /// What people owe you.
    pub owed: Vec<Balance>,
    /// What you owe.
    pub owing: Vec<Balance>,
}
