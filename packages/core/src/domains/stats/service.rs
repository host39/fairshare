use std::collections::BTreeMap;

use async_trait::async_trait;
use jiff::ToSpan;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::category;
use crate::domains::expense::DEFAULT_CATEGORY;
use crate::domains::group;
use crate::domains::person;
use crate::ports::store::Runtime;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;

/// What to sum up: everything a group spent, or `person`'s own share of all they take part in.
#[derive(Clone, Debug)]
pub struct StatsQuery {
    pub person: Uuid,
    pub group: Option<Uuid>,
    /// Empty for the group's, or the person's own.
    pub currency: String,
    /// A year before `to` when missing.
    pub from: Option<Date>,
    /// Today when missing.
    pub to: Option<Date>,
}

/// A [`StatsQuery`] with everything filled in.
#[derive(Clone, Copy, Debug)]
pub struct Spending {
    pub person: Uuid,
    pub group: Option<Uuid>,
    pub currency: &'static str,
    pub from: Date,
    pub to: Date,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CategorySpend {
    pub category: String,
    pub name: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MonthSpend {
    /// `YYYY-MM`.
    pub month: String,
    pub amount: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MemberSpend {
    pub person: Uuid,
    pub paid: i64,
    pub owed: i64,
}

#[derive(Clone, Debug)]
pub struct Stats {
    pub currency: &'static str,
    pub total: i64,
    /// The largest first.
    pub categories: Vec<CategorySpend>,
    pub months: Vec<MonthSpend>,
    pub members: Vec<MemberSpend>,
}

#[async_trait]
pub trait StatsRepository {
    /// The amount per category id.
    async fn category_spending(&mut self, query: Spending) -> DomainResult<Vec<(String, i64)>>;
    /// Every month with spending, the earliest first.
    async fn month_spending(&mut self, query: Spending) -> DomainResult<Vec<MonthSpend>>;
    /// The most paid first.
    async fn member_spending(&mut self, query: Spending) -> DomainResult<Vec<MemberSpend>>;
}

#[derive(Clone)]
pub struct StatsService {
    runtime: Runtime,
}

impl StatsService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    pub async fn summary(&self, query: StatsQuery) -> DomainResult<Stats> {
        let mut work = self.runtime.snapshot().await?;
        let default = match query.group {
            Some(id) => {
                group::member(&mut work, query.person, id)
                    .await?
                    .default_currency
            }
            None => {
                person::find(&mut work, query.person)
                    .await?
                    .default_currency
            }
        };
        let currency = if query.currency.is_empty() {
            default
        } else {
            money::lookup(&query.currency)
                .ok_or_else(|| DomainError::invalid("currency", "Unsupported currency."))?
                .code
        };
        let to = query.to.unwrap_or_else(|| work.today());
        let from = query.from.unwrap_or_else(|| to.saturating_sub(1.year()));
        if from > to {
            return Err(DomainError::invalid(
                "from",
                "The start date must be before the end date.",
            ));
        }
        let spending = Spending {
            person: query.person,
            group: query.group,
            currency,
            from,
            to,
        };
        let categories = work.db.category_spending(spending).await?;
        let ids = categories.iter().map(|(id, _)| id.as_str());
        let names = category::names(&mut work, ids.chain([DEFAULT_CATEGORY])).await?;
        // What was filed under a deleted category counts as General.
        let mut amounts = BTreeMap::<&str, i64>::new();
        for (id, amount) in &categories {
            let known = names.contains_key(id);
            let id = if known { id } else { DEFAULT_CATEGORY };
            *amounts.entry(id).or_default() += amount;
        }
        let total = amounts.values().sum();
        let mut categories: Vec<CategorySpend> = amounts
            .into_iter()
            .map(|(id, amount)| CategorySpend {
                category: id.to_owned(),
                name: names.get(id).cloned().unwrap_or_default(),
                amount,
            })
            .collect();
        categories.sort_by_key(|spend| std::cmp::Reverse(spend.amount));
        Ok(Stats {
            currency,
            total,
            categories,
            months: work.db.month_spending(spending).await?,
            members: work.db.member_spending(spending).await?,
        })
    }
}
