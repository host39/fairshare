use std::collections::BTreeMap;
use std::fmt::Write;

use fairshare_contracts::{
    ActivityResponse, CategoryEntry, ExpenseResponse, FriendResponse, GroupBalances, GroupResponse,
    MeResponse, MyBalances,
};
use schemars::JsonSchema;
use serde::Deserialize;
use uuid::Uuid;

use crate::api::{Api, ToolError};
use crate::tools::amount::{balances, format};
use crate::tools::render::{People, email, quote};

const MAX_LIMIT: u32 = 200;

fn friend_line(friend: &FriendResponse) -> String {
    let user = &friend.user;
    format!(
        "- {} <{}> (id {}): {}\n",
        quote(&user.name),
        email(user),
        user.id,
        balances(&friend.balances)
    )
}

pub async fn overview(api: &Api) -> Result<String, ToolError> {
    let me: MeResponse = api.get("/me").await?;
    let totals: MyBalances = api.get("/me/balances").await?;
    let groups = api.list::<GroupResponse>("/groups").await?;
    let friends = api.list::<FriendResponse>("/friends").await?;
    let user = &me.user;
    let mut text = format!(
        "You are {} <{}> (id {}), default currency {}, role {}.\n\
         Net balance: {}. Owed to you: {}. You owe: {}.\n\nGroups:\n",
        quote(&user.name),
        email(user),
        user.id,
        user.default_currency,
        me.role,
        balances(&totals.balances),
        balances(&totals.owed),
        balances(&totals.owing),
    );
    for group in &groups.items {
        let _ = writeln!(
            text,
            "- {} {} (id {}, {} members): {}",
            quote(&group.emoji),
            quote(&group.name),
            group.id,
            group.members.len(),
            balances(&group.balances)
        );
    }
    text.push_str("\nFriends:\n");
    text.extend(friends.items.iter().map(friend_line));
    Ok(text)
}

pub async fn groups(api: &Api) -> Result<String, ToolError> {
    let groups = api.list::<GroupResponse>("/groups").await?;
    if groups.items.is_empty() {
        return Ok("No groups yet.".to_owned());
    }
    let mut text = String::new();
    for group in &groups.items {
        let members: Vec<String> = group
            .members
            .iter()
            .map(|member| format!("{} ({})", quote(&member.name), member.id))
            .collect();
        let _ = writeln!(
            text,
            "{} {}\n  id: {}, currency {}, simplify debts {}\n  members: {}\n  your balance: {}",
            quote(&group.emoji),
            quote(&group.name),
            group.id,
            group.default_currency,
            group.simplify_debts,
            members.join(", "),
            balances(&group.balances)
        );
    }
    Ok(text)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GroupArgs {
    /// The group's id.
    group_id: Uuid,
}

pub async fn group(api: &Api, args: &GroupArgs) -> Result<String, ToolError> {
    let path = format!("/groups/{}", args.group_id);
    let group: GroupResponse = api.get(&path).await?;
    let sheet: GroupBalances = api.get(&format!("{path}/balances")).await?;
    let recent = format!("/expenses?groupId={}&limit=10", args.group_id);
    let recent = api.list::<ExpenseResponse>(&recent).await?;
    let people = People::of(&group.members);
    let mut text = format!(
        "{} {} (id {}), default currency {}, simplify debts {}\n\nBalances:\n",
        quote(&group.emoji),
        quote(&group.name),
        group.id,
        group.default_currency,
        group.simplify_debts
    );
    for member in &sheet.members {
        let (name, id) = (people.name(member.user_id), member.user_id);
        let _ = writeln!(text, "- {name} ({id}): {}", balances(&member.balances));
    }
    text.push_str("\nTo settle up:\n");
    if sheet.debts.is_empty() {
        text.push_str("- everyone is settled up\n");
    }
    for debt in &sheet.debts {
        let (from, to) = (people.name(debt.from), people.name(debt.to));
        let amount = format(debt.amount, &debt.currency);
        let _ = writeln!(text, "- {from} pays {to} {amount}");
    }
    text.push_str("\nRecent expenses:\n");
    text.extend(recent.items.iter().map(|expense| people.line(expense)));
    Ok(text)
}

pub async fn friends(api: &Api) -> Result<String, ToolError> {
    let friends = api.list::<FriendResponse>("/friends").await?;
    if friends.items.is_empty() {
        return Ok("No friends yet.".to_owned());
    }
    Ok(friends.items.iter().map(friend_line).collect())
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ListArgs {
    /// Only expenses in this group.
    group_id: Option<Uuid>,
    /// Only expenses shared with this friend.
    friend_id: Option<Uuid>,
    /// Text to look for in descriptions and notes.
    query: Option<String>,
    /// The first day, as YYYY-MM-DD.
    from: Option<String>,
    /// The last day, as YYYY-MM-DD.
    to: Option<String>,
    /// How many to return: 25 unless given, at most 200.
    limit: Option<u32>,
    /// How many to skip, for the next page.
    offset: Option<u32>,
}

impl ListArgs {
    fn path(&self) -> String {
        let mut path = format!(
            "/expenses?limit={}&offset={}",
            self.limit.unwrap_or(25).clamp(1, MAX_LIMIT),
            self.offset.unwrap_or_default()
        );
        for (name, id) in [("groupId", self.group_id), ("friendId", self.friend_id)] {
            if let Some(id) = id {
                let _ = write!(path, "&{name}={id}");
            }
        }
        for (name, value) in [("q", &self.query), ("from", &self.from), ("to", &self.to)] {
            if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
                let _ = write!(path, "&{name}={}", encode(value));
            }
        }
        path
    }
}

/// Percent-encodes everything but letters, digits, `-`, `.`, `_` and `~`.
fn encode(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            text.push(char::from(byte));
        } else {
            let _ = write!(text, "%{byte:02X}");
        }
    }
    text
}

pub async fn expenses(api: &Api, args: &ListArgs) -> Result<String, ToolError> {
    let (_, people) = People::load(api).await?;
    let page = api.list::<ExpenseResponse>(&args.path()).await?;
    let (count, total) = (page.items.len() as u64, page.total);
    let mut text = format!("{count} of {total} matching expenses:\n");
    text.extend(page.items.iter().map(|expense| people.line(expense)));
    let offset = u64::from(args.offset.unwrap_or_default());
    let end = offset + count;
    if count > 0 && end < total {
        let _ = writeln!(
            text,
            "Showing {} to {end} of {total}. Pass offset {end} to see more.",
            offset + 1
        );
    }
    Ok(text)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExpenseArgs {
    /// The expense's id.
    pub expense_id: Uuid,
}

pub async fn expense(api: &Api, args: &ExpenseArgs) -> Result<String, ToolError> {
    let (_, people) = People::load(api).await?;
    let expense: ExpenseResponse = api.get(&format!("/expenses/{}", args.expense_id)).await?;
    let amount = |amount| format(amount, &expense.currency);
    let mut text = format!(
        "{} ({}), {} on {}, category {}, split {}\n",
        quote(&expense.description),
        expense.kind,
        amount(expense.total),
        expense.date,
        expense.category,
        expense.split_method
    );
    if let Some(group) = expense.group_id {
        let _ = writeln!(text, "Group id: {group}");
    }
    if !expense.notes.is_empty() {
        let _ = writeln!(text, "Notes: {}", quote(&expense.notes));
    }
    for share in &expense.shares {
        let name = people.name(share.user_id);
        let (paid, owed) = (amount(share.paid), amount(share.owed));
        let _ = writeln!(text, "- {name} paid {paid}, owes {owed}");
    }
    for item in &expense.items {
        let names: Vec<String> = item.user_ids.iter().map(|id| people.name(*id)).collect();
        let (name, cost) = (quote(&item.name), amount(item.amount));
        let _ = writeln!(text, "  item {name} {cost}: {}", names.join(", "));
    }
    if expense.deleted {
        text.push_str("This expense is deleted.\n");
    }
    Ok(text)
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ActivityArgs {
    /// How many to return: 20 unless given, at most 200.
    limit: Option<u32>,
}

pub async fn activity(api: &Api, args: &ActivityArgs) -> Result<String, ToolError> {
    let limit = args.limit.unwrap_or(20).clamp(1, MAX_LIMIT);
    let feed = format!("/activity?limit={limit}");
    let feed = api.list::<ActivityResponse>(&feed).await?;
    if feed.items.is_empty() {
        return Ok("No activity yet.".to_owned());
    }
    let mut text = String::new();
    for entry in &feed.items {
        let day = entry.created_at.get(..10).unwrap_or(&entry.created_at);
        let _ = writeln!(text, "- {day} {}", quote(&entry.summary));
    }
    Ok(text)
}

pub async fn categories(api: &Api) -> Result<String, ToolError> {
    let entries = api.list::<CategoryEntry>("/categories").await?;
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in entries.items {
        let category = entry.category;
        // Payments are recorded with their own tool, and a category someone else made is not the
        // caller's to use.
        if category.id == "payment" || (entry.custom && !entry.mine) {
            continue;
        }
        let label = if entry.custom {
            format!("{} ({}, custom)", category.id, quote(&category.name))
        } else {
            format!("{} ({})", category.id, category.name)
        };
        groups.entry(category.group).or_default().push(label);
    }
    let mut text = String::new();
    for (group, labels) in groups {
        let _ = writeln!(text, "{group}: {}", labels.join(", "));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_query() {
        let args: ListArgs =
            serde_json::from_str(r#"{ "query": "R&D 50% ü", "limit": 900, "from": "2026-01-01" }"#)
                .expect("arguments");
        assert_eq!(
            args.path(),
            "/expenses?limit=200&offset=0&q=R%26D%2050%25%20%C3%BC&from=2026-01-01"
        );
        assert!(serde_json::from_str::<ListArgs>(r#"{ "group": "x" }"#).is_err());
    }
}
