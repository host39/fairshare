//! How the domain looks in responses, for the routes that share it.

use std::collections::HashMap;

use fairshare_contracts::{Balance, Debt, Item, Payer, UserResponse};
use fairshare_core::domains::person::{Person, PersonService};
use fairshare_core::domains::{balance, expense};
use fairshare_core::shared::money::{Balances, tidy};
use jiff::{Timestamp, Unit};
use uuid::Uuid;

/// The size of profile pictures, in pixels.
const PICTURE: u32 = 160;

/// A time to the second.
pub fn stamp(time: Timestamp) -> String {
    rounded(time, Unit::Second)
}

/// A time to the microsecond, all the database keeps. An expense's `updatedAt` names the version
/// an edit starts from, and two edits within a second must not look the same.
pub fn version(time: Timestamp) -> String {
    rounded(time, Unit::Microsecond)
}

fn rounded(time: Timestamp, unit: Unit) -> String {
    let options = jiff::TimestampRound::new()
        .smallest(unit)
        .mode(jiff::RoundMode::Floor);
    time.round(options).unwrap_or(time).to_string()
}

pub fn balances(balances: &Balances) -> Vec<Balance> {
    balances
        .iter()
        .map(|(currency, amount)| Balance {
            currency: currency.to_owned(),
            amount,
        })
        .collect()
}

pub fn debts(debts: Vec<balance::Debt>) -> Vec<Debt> {
    debts
        .into_iter()
        .map(|debt| Debt {
            from: debt.from,
            to: debt.to,
            currency: debt.currency,
            amount: debt.amount,
        })
        .collect()
}

pub fn user(people: &PersonService, person: &Person) -> UserResponse {
    UserResponse {
        id: person.id,
        email: person.email.clone(),
        name: person.name.clone(),
        default_currency: person.default_currency.to_owned(),
        avatar_color: person.avatar_color.clone(),
        avatar_url: people.picture(person, PICTURE),
        status: person.status().as_str().to_owned(),
    }
}

/// A split value as written, in plain form, or nothing for an even split.
pub fn split_value(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| tidy(value))
}

pub fn items(items: Vec<expense::Item>) -> Vec<Item> {
    items
        .into_iter()
        .map(|item| Item {
            name: item.name,
            amount: item.amount,
            user_ids: item.people,
        })
        .collect()
}

pub fn payers(payers: Vec<expense::Payer>) -> Vec<Payer> {
    payers
        .into_iter()
        .map(|payer| Payer {
            user_id: payer.person,
            amount: payer.amount,
        })
        .collect()
}

/// Sorted, so the same import always answers the same body.
pub fn ids(ids: HashMap<Uuid, Uuid>) -> std::collections::BTreeMap<Uuid, Uuid> {
    ids.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_times_without_rounding_up() {
        let time: Timestamp = "2026-12-22T10:00:59.9999999Z".parse().expect("time");
        assert_eq!(stamp(time), "2026-12-22T10:00:59Z");
        assert_eq!(version(time), "2026-12-22T10:00:59.999999Z");
    }

    #[test]
    fn writes_split_values_in_plain_form() {
        assert_eq!(split_value(""), None);
        assert_eq!(split_value(".5").as_deref(), Some("0.5"));
    }
}
