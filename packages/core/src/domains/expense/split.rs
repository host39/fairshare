use std::collections::BTreeMap;

use jiff::civil::{Date, date};
use jiff::{Timestamp, ToSpan};
use uuid::Uuid;

use crate::domains::expense::category::{DEFAULT_CATEGORY, PAYMENT_CATEGORY, built_in, is_custom};
use crate::domains::expense::model::{Item, Method, Share};
use crate::domains::expense::recurrence::Recurrence;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::{self, Decimal};
use crate::shared::text;

/// The largest total, about ten billion in most currencies, so sums stay far from overflowing.
pub const MAX_TOTAL: i64 = 1_000_000_000_000;

/// The most payers, people in a split, and people on one item. Groups hold fewer.
const MAX_PEOPLE: usize = 200;
const MAX_ITEMS: usize = 200;
const MAX_DESCRIPTION: usize = 120;
const MAX_NOTES: usize = 2000;
const MAX_ITEM_NAME: usize = 120;

/// The first date an expense can have. Dates also end a year from today, so a typo cannot start
/// a series that runs for centuries.
const FIRST_DAY: Date = date(2000, 1, 1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Payer {
    pub person: Uuid,
    pub amount: i64,
}

/// One person in a split. What `value` means depends on the method; it is empty in an equal one.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SplitInput {
    pub person: Uuid,
    pub value: String,
}

/// An expense as someone sent it. Empty text means the default.
#[derive(Clone, Debug, Default)]
pub struct ExpenseInput {
    /// Chosen by a device that was offline, so sending it twice makes one expense.
    pub id: Option<Uuid>,
    pub group: Option<Uuid>,
    pub description: String,
    pub currency: String,
    pub total: i64,
    pub date: String,
    pub category: String,
    pub notes: String,
    pub method: String,
    pub payers: Vec<Payer>,
    pub splits: Vec<SplitInput>,
    pub items: Vec<Item>,
    pub tax: i64,
    pub tip: i64,
    pub receipt: Option<Uuid>,
    pub recurrence: String,
    /// The version an edit was made to. The edit is refused when the expense changed since.
    pub updated_at: Option<Timestamp>,
}

/// A checked expense, with what everyone paid and owes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Normalized {
    pub description: String,
    pub currency: &'static str,
    pub total: i64,
    pub date: Date,
    pub category: String,
    pub notes: String,
    pub method: Method,
    pub shares: Vec<Share>,
    pub items: Vec<Item>,
    pub tax: i64,
    pub tip: i64,
    pub receipt: Option<Uuid>,
    pub recurrence: Recurrence,
}

/// What each person owes, and the split value they had.
type Owed = BTreeMap<Uuid, (i64, String)>;

/// Checks `input` and works out everyone's share. The apps have the same rules in
/// `packages/ledger`; `spec/vectors.json` checks both, down to the field and the message.
pub fn normalize(input: ExpenseInput, today: Date) -> DomainResult<Normalized> {
    let description = text::squash(&input.description);
    if description.is_empty() {
        return refuse("description", "Add a description.");
    }
    if text::length(&description) > MAX_DESCRIPTION {
        return refuse("description", "Keep the description under 120 characters.");
    }
    let notes = input.notes.trim();
    if text::length(notes) > MAX_NOTES {
        return refuse("notes", "Notes are limited to 2000 characters.");
    }
    let Some(currency) = money::lookup(&input.currency) else {
        return refuse("currency", "Unsupported currency.");
    };
    if input.total <= 0 {
        return refuse("total", "The amount must be greater than zero.");
    }
    if input.total > MAX_TOTAL {
        return refuse("total", "The amount is too large.");
    }
    let category = category(&input.category)?;
    let Ok(recurrence) = or_default(&input.recurrence) else {
        return refuse("recurrence", "Unknown recurrence.");
    };
    let date = expense_date(&input.date, today)?;
    let paid = payers(&input.payers, input.total)?;
    let Ok(method) = or_default(&input.method) else {
        // The people come first, as in every other method.
        people(&input.splits)?;
        return refuse("splitMethod", "Unknown split method.");
    };
    let mut content = Normalized {
        description,
        currency: currency.code,
        total: input.total,
        date,
        category,
        notes: notes.to_owned(),
        method,
        shares: Vec::new(),
        items: Vec::new(),
        tax: 0,
        tip: 0,
        receipt: input.receipt,
        recurrence,
    };
    let mut owed = if method == Method::Itemized {
        content.items = input.items;
        content.tax = input.tax;
        content.tip = input.tip;
        itemized(&mut content)?
    } else {
        split(method, &input.splits, input.total)?
    };
    for person in paid.keys() {
        owed.entry(*person).or_default();
    }
    content.shares = owed
        .into_iter()
        .map(|(person, (owed, value))| Share {
            person,
            paid: paid.get(&person).copied().unwrap_or(0),
            owed,
            value,
        })
        .collect();
    Ok(content)
}

fn refuse<T>(field: &str, message: &str) -> DomainResult<T> {
    Err(DomainError::invalid(field, message))
}

fn or_default<T: Default + std::str::FromStr>(value: &str) -> Result<T, T::Err> {
    if value.is_empty() {
        Ok(T::default())
    } else {
        value.parse()
    }
}

fn category(id: &str) -> DomainResult<String> {
    let id = if id.is_empty() { DEFAULT_CATEGORY } else { id };
    if id == PAYMENT_CATEGORY {
        return refuse(
            "category",
            "That category is only for payments. Choose another one.",
        );
    }
    if built_in(id).is_none() && !is_custom(id) {
        return refuse("category", "Unknown category.");
    }
    Ok(id.to_owned())
}

/// Reads `YYYY-MM-DD`, or today when it is empty.
fn expense_date(text: &str, today: Date) -> DomainResult<Date> {
    let date = if text.is_empty() {
        today
    } else {
        parse_date(text).ok_or_else(|| DomainError::invalid("date", "Use a YYYY-MM-DD date."))?
    };
    if date < FIRST_DAY || date > today.saturating_add(1.year()) {
        return refuse("date", "Choose a date from 2000 up to a year from today.");
    }
    Ok(date)
}

/// A date written as `YYYY-MM-DD` and in no other way.
pub(crate) fn parse_date(text: &str) -> Option<Date> {
    text.parse::<Date>()
        .ok()
        .filter(|date| date.to_string() == text)
}

fn payers(payers: &[Payer], total: i64) -> DomainResult<BTreeMap<Uuid, i64>> {
    if payers.is_empty() {
        return refuse("payers", "Choose who paid.");
    }
    if payers.len() > MAX_PEOPLE {
        return refuse(
            "payers",
            &format!("At most {MAX_PEOPLE} people can pay for one expense."),
        );
    }
    let mut paid = BTreeMap::new();
    for payer in payers {
        if payer.person.is_nil() {
            return refuse("payers", "Every payer needs a user.");
        }
        if paid.contains_key(&payer.person) {
            return refuse("payers", "A person is listed as payer twice.");
        }
        if !(0..=MAX_TOTAL).contains(&payer.amount) {
            return refuse("payers", "Paid amounts must be positive.");
        }
        paid.insert(payer.person, payer.amount);
    }
    if paid.values().sum::<i64>() != total {
        return refuse("payers", "Paid amounts must add up to the total.");
    }
    Ok(paid)
}

/// Checks who shares the expense.
fn people(splits: &[SplitInput]) -> DomainResult<()> {
    if splits.is_empty() {
        return refuse("splits", "Choose who this expense is split between.");
    }
    if splits.len() > MAX_PEOPLE {
        return refuse(
            "splits",
            &format!("An expense can be split between at most {MAX_PEOPLE} people."),
        );
    }
    if !distinct(splits.iter().map(|split| split.person)) {
        return refuse("splits", "Each person can appear in the split once.");
    }
    Ok(())
}

fn distinct(people: impl Iterator<Item = Uuid>) -> bool {
    let mut seen = std::collections::HashSet::new();
    people.into_iter().all(|id| !id.is_nil() && seen.insert(id))
}

fn split(method: Method, splits: &[SplitInput], total: i64) -> DomainResult<Owed> {
    people(splits)?;
    let values: Vec<&str> = splits.iter().map(|split| split.value.trim()).collect();
    let parts = match method {
        Method::Exact => exact(&values, total)?,
        Method::Percent | Method::Shares => weighted(&values, total, method == Method::Percent)?,
        Method::Adjustment => adjusted(&values, total)?,
        Method::Equal | Method::Itemized => money::even(total, values.len()),
    };
    Ok(splits
        .iter()
        .zip(values)
        .zip(parts)
        .map(|((split, value), part)| {
            let value = if method == Method::Equal { "" } else { value };
            (split.person, (part, value.to_owned()))
        })
        .collect())
}

/// Everyone's amount in minor units, which add up to the total.
fn exact(values: &[&str], total: i64) -> DomainResult<Vec<i64>> {
    let parts = values
        .iter()
        .map(|value| match whole(value)? {
            amount if amount < 0 => refuse("splits", "Amounts cannot be negative."),
            amount => Ok(amount),
        })
        .collect::<DomainResult<Vec<_>>>()?;
    if parts.iter().sum::<i64>() != total {
        return refuse("splits", "Amounts must add up to the total.");
    }
    Ok(parts)
}

/// The total in proportion to percentages, which add up to 100, or shares.
fn weighted(values: &[&str], total: i64, percent: bool) -> DomainResult<Vec<i64>> {
    let weights = values
        .iter()
        .map(|value| {
            Decimal::parse(value)
                .map(Decimal::scaled)
                .filter(|weight| *weight >= 0)
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| DomainError::invalid("splits", "Use positive numbers."))?;
    if percent && weights.iter().sum::<i128>() != Decimal::HUNDRED.scaled() {
        return refuse("splits", "Percentages must add up to 100.");
    }
    money::allocate(total, &weights)
        .ok_or_else(|| DomainError::invalid("splits", "At least one share must be above zero."))
}

/// An even split of what is left after everyone's own adjustment in minor units. An empty value
/// is no adjustment.
fn adjusted(values: &[&str], total: i64) -> DomainResult<Vec<i64>> {
    let mut parts = values
        .iter()
        .map(|value| {
            if value.is_empty() {
                Ok(0)
            } else {
                whole(value)
            }
        })
        .collect::<DomainResult<Vec<_>>>()?;
    let rest = money::even(total - parts.iter().sum::<i64>(), parts.len());
    for (part, rest) in parts.iter_mut().zip(rest) {
        *part += rest;
    }
    if parts.iter().any(|part| *part < 0) {
        return refuse(
            "splits",
            "Adjustments leave someone owing a negative amount.",
        );
    }
    Ok(parts)
}

fn whole(value: &str) -> DomainResult<i64> {
    let Some(amount) = Decimal::parse(value).and_then(Decimal::whole) else {
        return refuse("splits", "Amounts must be whole numbers of minor units.");
    };
    if amount.abs() > MAX_TOTAL {
        return refuse("splits", "Amount is too large.");
    }
    Ok(amount)
}

/// Shares every item evenly among its people, then tax and tip in proportion to what each person
/// had.
fn itemized(content: &mut Normalized) -> DomainResult<Owed> {
    if content.items.is_empty() {
        return refuse("items", "Add at least one item.");
    }
    if content.items.len() > MAX_ITEMS {
        return refuse(
            "items",
            &format!("An expense can have at most {MAX_ITEMS} items."),
        );
    }
    if content.tax < 0 || content.tip < 0 {
        return refuse("tax", "Tax and tip cannot be negative.");
    }
    if content.tax > MAX_TOTAL || content.tip > MAX_TOTAL {
        return refuse("tax", "Tax and tip are too large.");
    }
    // In the order people first appear, which decides who gets the units left over.
    let mut order: Vec<Uuid> = Vec::new();
    let mut subtotals = BTreeMap::<Uuid, i64>::new();
    let mut sum = 0;
    for item in &mut content.items {
        check_item(item)?;
        let parts = money::even(item.amount, item.people.len());
        for (person, part) in item.people.iter().zip(parts) {
            if !subtotals.contains_key(person) {
                order.push(*person);
            }
            *subtotals.entry(*person).or_default() += part;
        }
        sum += item.amount;
    }
    if sum + content.tax + content.tip != content.total {
        return refuse("total", "Items plus tax and tip must equal the total.");
    }
    let weights: Vec<i128> = order
        .iter()
        .map(|person| i128::from(subtotals[person]))
        .collect();
    let extra = money::allocate(content.tax + content.tip, &weights)
        .ok_or_else(|| DomainError::invalid("items", "Items must have a positive total."))?;
    Ok(order
        .into_iter()
        .zip(extra)
        .map(|(person, extra)| (person, (subtotals[&person] + extra, String::new())))
        .collect())
}

fn check_item(item: &mut Item) -> DomainResult<()> {
    item.name = text::squash(&item.name);
    if item.name.is_empty() {
        "Item".clone_into(&mut item.name);
    }
    if text::length(&item.name) > MAX_ITEM_NAME {
        return refuse("items", "Item names are limited to 120 characters.");
    }
    if !(1..=MAX_TOTAL).contains(&item.amount) {
        return refuse("items", "Item amounts must be greater than zero.");
    }
    if item.people.is_empty() {
        return refuse("items", "Assign every item to at least one person.");
    }
    if item.people.len() > MAX_PEOPLE {
        return refuse(
            "items",
            &format!("An item can be shared by at most {MAX_PEOPLE} people."),
        );
    }
    if !distinct(item.people.iter().copied()) {
        return refuse("items", "Each person can be assigned to an item once.");
    }
    Ok(())
}

/// Turns decimal text into minor units, up to the largest total an expense can have.
pub fn minor_units(text: &str, exponent: u32) -> Option<i64> {
    money::minor_units(text, exponent, MAX_TOTAL)
}
