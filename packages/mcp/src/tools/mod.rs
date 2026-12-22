//! The tools: their names, what they take, and what assistants read back.

mod amount;
mod read;
mod render;
mod split;
#[cfg(test)]
mod tests;
mod write;

use std::sync::LazyLock;

use rmcp::handler::server::common::{schema_for_empty_input, schema_for_input};
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;

use crate::api::{Api, ToolError};
use crate::tools::read::{ActivityArgs, ExpenseArgs, GroupArgs, ListArgs};
use crate::tools::write::{AddArgs, PaymentArgs, RemindArgs};

/// What a host may do without asking the person first.
#[derive(Clone, Copy)]
enum Effect {
    /// Reads the person's own data.
    Reads,
    /// Adds something that can be edited or deleted in the app.
    Adds,
    /// Adds something and reaches another person, for example by email.
    Reaches,
    /// Deletes something. A second call changes nothing more.
    Deletes,
}

impl Effect {
    fn annotations(self, title: &str) -> ToolAnnotations {
        let hints = ToolAnnotations::with_title(title);
        match self {
            Self::Reads => hints.read_only(true).idempotent(true).open_world(false),
            Self::Adds => hints.read_only(false).destructive(false).open_world(false),
            Self::Reaches => hints.read_only(false).destructive(false).open_world(true),
            Self::Deletes => hints
                .read_only(false)
                .destructive(true)
                .idempotent(true)
                .open_world(false),
        }
    }
}

fn tool(
    name: &'static str,
    title: &str,
    description: &'static str,
    effect: Effect,
    input: impl Into<std::sync::Arc<JsonObject>>,
) -> Tool {
    Tool::new(name, description, input)
        .with_title(title)
        .with_annotations(effect.annotations(title))
}

fn input<T: JsonSchema + 'static>() -> std::sync::Arc<JsonObject> {
    schema_for_input::<T>().expect("arguments are an object")
}

static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    vec![
        tool(
            "get_overview",
            "Overview",
            "Who the user is, their total balances, groups and friends with balances.",
            Effect::Reads,
            schema_for_empty_input(),
        ),
        tool(
            "list_groups",
            "List groups",
            "The user's groups with ids, members and the user's balance in each.",
            Effect::Reads,
            schema_for_empty_input(),
        ),
        tool(
            "get_group",
            "Group details",
            "One group: every member's balance, the payments that settle it and recent expenses.",
            Effect::Reads,
            input::<GroupArgs>(),
        ),
        tool(
            "list_friends",
            "List friends",
            "Friends with ids, email addresses and the balance with each.",
            Effect::Reads,
            schema_for_empty_input(),
        ),
        tool(
            "list_expenses",
            "Search expenses",
            "Expenses and payments, newest first. Filter by group, friend, text or dates.",
            Effect::Reads,
            input::<ListArgs>(),
        ),
        tool(
            "get_expense",
            "Expense details",
            "One expense in full, with who paid and who owes what.",
            Effect::Reads,
            input::<ExpenseArgs>(),
        ),
        tool(
            "list_activity",
            "Recent activity",
            "What happened lately in the user's groups and with their friends.",
            Effect::Reads,
            input::<ActivityArgs>(),
        ),
        tool(
            "list_categories",
            "List categories",
            "Category ids for add_expense: the built-in ones and the user's own.",
            Effect::Reads,
            schema_for_empty_input(),
        ),
        tool(
            "add_expense",
            "Add expense",
            "Adds a shared expense. Without other instructions the user paid, and it is split \
             equally between the user and the participants. In a group without participants or a \
             split, the group's default split applies, else every member takes an equal part.",
            Effect::Adds,
            input::<AddArgs>(),
        ),
        tool(
            "record_payment",
            "Record payment",
            "Records that one person paid another back.",
            Effect::Adds,
            input::<PaymentArgs>(),
        ),
        tool(
            "remind_to_settle",
            "Remind to settle up",
            "Emails someone who owes the user money a friendly reminder, about one group or \
             everything. At most one reminder per person and group in 24 hours.",
            Effect::Reaches,
            input::<RemindArgs>(),
        ),
        tool(
            "delete_expense",
            "Delete expense",
            "Deletes an expense or payment. It can be restored in the app.",
            Effect::Deletes,
            input::<ExpenseArgs>(),
        ),
    ]
});

pub fn all() -> Vec<Tool> {
    TOOLS.clone()
}

pub async fn call(api: &Api, name: &str, arguments: JsonObject) -> Result<String, ToolError> {
    match name {
        "get_overview" => read::overview(api).await,
        "list_groups" => read::groups(api).await,
        "get_group" => read::group(api, &parse(arguments)?).await,
        "list_friends" => read::friends(api).await,
        "list_expenses" => read::expenses(api, &parse(arguments)?).await,
        "get_expense" => read::expense(api, &parse(arguments)?).await,
        "list_activity" => read::activity(api, &parse(arguments)?).await,
        "list_categories" => read::categories(api).await,
        "add_expense" => write::add_expense(api, parse(arguments)?).await,
        "record_payment" => write::record_payment(api, parse(arguments)?).await,
        "remind_to_settle" => write::remind(api, &parse(arguments)?).await,
        "delete_expense" => write::delete_expense(api, &parse(arguments)?).await,
        _ => Err(ToolError::Invalid(format!("There is no tool {name:?}."))),
    }
}

fn parse<T: DeserializeOwned>(arguments: JsonObject) -> Result<T, ToolError> {
    serde_json::from_value(arguments.into())
        .map_err(|error| ToolError::Invalid(format!("The arguments do not fit: {error}.")))
}
