//! Everything one device kept, sent once when it connects an account.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::catalog::CategoryInput;
use crate::expenses::ExpenseInput;
use crate::groups::GroupPatch;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportPerson {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportCategory {
    #[serde(flatten)]
    pub category: CategoryInput,
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportGroup {
    pub id: Uuid,
    #[serde(flatten)]
    pub group: GroupPatch,
    #[serde(default)]
    pub member_ids: Vec<Uuid>,
    /// People who left the group and are still in its expenses.
    #[serde(default)]
    pub former_member_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportExpense {
    /// `expense` (also when empty) or `payment`.
    #[serde(default)]
    pub kind: String,
    #[serde(flatten)]
    pub expense: ExpenseInput,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportComment {
    pub id: Uuid,
    pub expense_id: Uuid,
    /// Whoever wrote it, one of `people` or you.
    pub user_id: Uuid,
    pub body: String,
    pub created_at: String,
}

/// Ids are the ones the device gave. A second import of the same ids adds nothing twice.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportInput {
    /// Which of `people` you are.
    pub me_id: Uuid,
    pub people: Vec<ImportPerson>,
    #[serde(default)]
    pub categories: Vec<ImportCategory>,
    #[serde(default)]
    pub groups: Vec<ImportGroup>,
    #[serde(default)]
    pub expenses: Vec<ImportExpense>,
    #[serde(default)]
    pub comments: Vec<ImportComment>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportResponse {
    /// The id on the server for each imported person.
    pub people: BTreeMap<Uuid, Uuid>,
    pub categories: usize,
    pub groups: usize,
    pub expenses: usize,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_flattened_groups_and_expenses() {
        let id = Uuid::from_u128(1);
        let input: ImportInput = serde_json::from_value(json!({
            "meId": id,
            "people": [{ "id": id, "name": "Ana" }],
            "groups": [{ "id": id, "name": "Flat", "memberIds": [id], "defaultSplit": null }],
            "expenses": [{
                "id": id, "description": "Rent", "currency": "EUR", "total": 100,
                "payers": [{ "userId": id, "amount": 100 }],
            }],
        }))
        .expect("reads");
        assert_eq!(input.groups[0].group.name.as_deref(), Some("Flat"));
        assert_eq!(input.groups[0].group.default_split, Some(None));
        assert_eq!(input.expenses[0].expense.id, Some(id));
        assert_eq!(input.expenses[0].kind, "");
    }
}
