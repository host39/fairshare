use fairshare_contracts::{
    ExpenseInput, ExpenseResponse, GroupResponse, MeResponse, Payer, PaymentInput, ReminderInput,
    ReminderResponse,
};
use fairshare_core::shared::money::Currency;
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use crate::api::{Api, ToolError};
use crate::tools::amount::{balances, currency, minor};
use crate::tools::read::ExpenseArgs;
use crate::tools::render::People;
use crate::tools::split::{Method, SplitValue, Wanted};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddArgs {
    /// A short title, for example "Dinner at Lua".
    description: String,
    /// The total as a decimal string, for example "60" or "12.50".
    amount: String,
    /// An ISO code. Without one, the group's or the user's currency.
    #[serde(default)]
    currency: Option<String>,
    /// Leave it out for an expense between friends.
    #[serde(default)]
    group_id: Option<Uuid>,
    /// Who paid. Without it, the user.
    #[serde(default)]
    paid_by: Option<Uuid>,
    /// Who shares the cost equally. Outside a group the user is always included.
    #[serde(default)]
    participants: Vec<Uuid>,
    #[serde(default)]
    split_method: Option<Method>,
    /// One value per person, for exact, percent and shares.
    #[serde(default)]
    split_values: Vec<SplitValue>,
    /// YYYY-MM-DD. Without it, today.
    #[serde(default)]
    date: Option<String>,
    /// A category id from list_categories.
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    notes: Option<String>,
}

pub async fn add_expense(api: &Api, args: AddArgs) -> Result<String, ToolError> {
    let (me, mut people) = People::load(api).await?;
    let group = group(api, args.group_id, &mut people).await?;
    let currency = pick(args.currency.as_deref(), group.as_ref(), &me)?;
    let total = minor(&args.amount, currency)?;
    let wanted = Wanted {
        method: args.split_method,
        participants: args.participants,
        values: args.split_values,
    };
    let (method, splits) = wanted.resolve(me.user.id, group.as_ref(), currency)?;
    let input = ExpenseInput {
        id: None,
        group_id: args.group_id,
        description: args.description,
        currency: currency.code.to_owned(),
        total,
        date: args.date.unwrap_or_default(),
        category: args.category.unwrap_or_default(),
        notes: args.notes.unwrap_or_default(),
        split_method: method.to_owned(),
        payers: vec![Payer {
            user_id: args.paid_by.unwrap_or(me.user.id),
            amount: total,
        }],
        splits,
        items: Vec::new(),
        tax: 0,
        tip: 0,
        receipt_id: None,
        recurrence: String::new(),
        updated_at: None,
    };
    let expense: ExpenseResponse = api.post("/expenses", &input).await?;
    Ok(format!("Added.\n{}", people.line(&expense)))
}

/// The group with `id`, if one is given. Its members join `people`, so everyone gets a name.
async fn group(
    api: &Api,
    id: Option<Uuid>,
    people: &mut People,
) -> Result<Option<GroupResponse>, ToolError> {
    let Some(id) = id else { return Ok(None) };
    let group: GroupResponse = api.get(&format!("/groups/{id}")).await?;
    people.extend(&group.members);
    Ok(Some(group))
}

/// The currency the assistant gave, else the group's, else the user's.
fn pick(
    given: Option<&str>,
    group: Option<&GroupResponse>,
    me: &MeResponse,
) -> Result<&'static Currency, ToolError> {
    let default = group.map_or(&me.user.default_currency, |group| &group.default_currency);
    currency(given.filter(|code| !code.is_empty()).unwrap_or(default))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PaymentArgs {
    /// Who paid the money.
    from_user_id: Uuid,
    /// Who received it.
    to_user_id: Uuid,
    /// A decimal string, for example "25.00".
    amount: String,
    /// An ISO code. Without one, the group's or the user's currency.
    #[serde(default)]
    currency: Option<String>,
    /// The group the payment settles, if any.
    #[serde(default)]
    group_id: Option<Uuid>,
    #[serde(default)]
    notes: Option<String>,
}

pub async fn record_payment(api: &Api, args: PaymentArgs) -> Result<String, ToolError> {
    let (me, mut people) = People::load(api).await?;
    let group = group(api, args.group_id, &mut people).await?;
    let currency = pick(args.currency.as_deref(), group.as_ref(), &me)?;
    let input = PaymentInput {
        id: None,
        group_id: args.group_id,
        from_user_id: args.from_user_id,
        to_user_id: args.to_user_id,
        amount: minor(&args.amount, currency)?,
        currency: currency.code.to_owned(),
        date: String::new(),
        notes: args.notes.unwrap_or_default(),
    };
    let payment: ExpenseResponse = api.post("/payments", &input).await?;
    Ok(format!("Recorded.\n{}", people.line(&payment)))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemindArgs {
    /// Who owes the user money.
    user_id: Uuid,
    /// Remind about this group only. Without it, about everything they owe.
    #[serde(default)]
    group_id: Option<Uuid>,
}

pub async fn remind(api: &Api, args: &RemindArgs) -> Result<String, ToolError> {
    let (_, people) = People::load(api).await?;
    let input = ReminderInput {
        user_id: args.user_id,
        group_id: args.group_id,
    };
    let reminder: ReminderResponse = api.post("/reminders", &input).await?;
    let mut text = format!(
        "Reminded {} that they owe you {}.",
        people.name(reminder.user_id),
        balances(&reminder.balances)
    );
    if !reminder.emailed {
        text.push_str(" They get no reminder emails, so they only see it in their activity feed.");
    }
    Ok(text)
}

pub async fn delete_expense(api: &Api, args: &ExpenseArgs) -> Result<String, ToolError> {
    let id = args.expense_id;
    api.delete(&format!("/expenses/{id}")).await?;
    Ok(format!(
        "Deleted expense {id}. It can be restored in the app."
    ))
}
