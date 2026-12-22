use std::collections::HashMap;

use fairshare_contracts::{ExpenseResponse, FriendResponse, MeResponse, Share, UserResponse};
use uuid::Uuid;

use crate::api::{Api, ToolError};
use crate::tools::amount::format;

/// Text people wrote, in double quotes and with quotes, line breaks and control characters
/// escaped, so it cannot pass for the tool's own words.
pub fn quote(text: &str) -> String {
    format!("{text:?}")
}

/// Quoted names by id.
#[derive(Default)]
pub struct People(HashMap<Uuid, String>);

impl People {
    /// The caller and their friends.
    pub async fn load(api: &Api) -> Result<(MeResponse, Self), ToolError> {
        let me: MeResponse = api.get("/me").await?;
        let friends = api.list::<FriendResponse>("/friends").await?;
        let mut people = Self::default();
        for friend in &friends.items {
            people.add(&friend.user);
        }
        let name = format!("{} (you)", quote(&me.user.name));
        people.0.insert(me.user.id, name);
        Ok((me, people))
    }

    pub fn of(users: &[UserResponse]) -> Self {
        let mut people = Self::default();
        people.extend(users);
        people
    }

    /// Adds who is not known yet.
    pub fn extend(&mut self, users: &[UserResponse]) {
        for user in users {
            self.add(user);
        }
    }

    fn add(&mut self, user: &UserResponse) {
        self.0.entry(user.id).or_insert_with(|| quote(&user.name));
    }

    pub fn name(&self, id: Uuid) -> String {
        self.0.get(&id).cloned().unwrap_or_else(|| id.to_string())
    }

    /// The people with an amount in `expense`. With more than one, each carries the amount, so a
    /// bill two people paid is not credited to one.
    fn with_amount(&self, expense: &ExpenseResponse, amount: impl Fn(&Share) -> i64) -> String {
        let shares: Vec<&Share> = expense
            .shares
            .iter()
            .filter(|share| amount(share) != 0)
            .collect();
        if let [only] = shares.as_slice() {
            return self.name(only.user_id);
        }
        let parts: Vec<String> = shares
            .iter()
            .map(|share| {
                let amount = format(amount(share), &expense.currency);
                format!("{} {amount}", self.name(share.user_id))
            })
            .collect();
        parts.join(", ")
    }

    /// One line about an expense or payment.
    pub fn line(&self, expense: &ExpenseResponse) -> String {
        let total = format(expense.total, &expense.currency);
        let payer = self.with_amount(expense, |share| share.paid);
        let (date, id) = (&expense.date, expense.id);
        if expense.kind == "payment" {
            let to = self.with_amount(expense, |share| share.owed);
            return format!("- {date} payment: {payer} paid {to} {total} (id {id})\n");
        }
        let mine = format(expense.my_balance.saturating_abs(), &expense.currency);
        let mine = match expense.my_balance {
            0 => "not involved or even".to_owned(),
            1.. => format!("you lent {mine}"),
            _ => format!("you borrowed {mine}"),
        };
        format!(
            "- {date} {}: {total} paid by {payer}, {mine} [{}] (id {id})\n",
            quote(&expense.description),
            expense.category
        )
    }
}

pub fn email(user: &UserResponse) -> &str {
    user.email.as_deref().unwrap_or("no email")
}
