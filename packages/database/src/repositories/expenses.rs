use std::collections::HashMap;

use async_trait::async_trait;
use fairshare_core::domains::expense::{
    Due, Expense, ExpenseFilter, ExpenseRepository, Item, Recurrence, Share,
};
use fairshare_core::{BoxError, DomainError, DomainResult, PaginatedResult};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgArguments, PgRow};
use sqlx::types::Json;
use sqlx::{Arguments, Postgres, QueryBuilder, Row};
use uuid::Uuid;

use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

/// Restricts `expenses e` to those person `$1` may see: the rule `expense::access` states, as a
/// condition so that pages and totals count only those. The two change together.
macro_rules! visible {
    () => {
        "(EXISTS (SELECT 1 FROM group_members m
            WHERE m.group_id = e.group_id AND m.person_id = $1 AND m.left_at IS NULL)
          OR EXISTS (SELECT 1 FROM expense_shares s
            WHERE s.expense_id = e.id AND s.person_id = $1))"
    };
}
pub(crate) use visible;

macro_rules! select {
    ($rest:expr) => {
        concat!(
            "SELECT e.*, (SELECT count(*) FROM comments c WHERE c.expense_id = e.id) AS comments
             FROM expenses e ",
            $rest
        )
    };
}

/// [`Item`] as the `items` column has it.
#[derive(Deserialize, Serialize)]
struct SavedItem {
    name: String,
    amount: i64,
    people: Vec<Uuid>,
}

fn saved(items: &[Item]) -> Json<Vec<SavedItem>> {
    let items = items.iter().map(|item| SavedItem {
        name: item.name.clone(),
        amount: item.amount,
        people: item.people.clone(),
    });
    Json(items.collect())
}

/// An expense whose shares are still to be read.
fn expense(row: PgRow) -> sqlx::Result<Expense> {
    let items: Vec<SavedItem> = row.json("items")?;
    let anchor_day = row.try_get::<Option<i32>, _>("anchor_day")?;
    Ok(Expense {
        id: row.try_get("id")?,
        group: row.try_get("group_id")?,
        kind: row.parsed("kind")?,
        description: row.try_get("description")?,
        category: row.try_get("category")?,
        currency: row.currency("currency")?,
        total: row.try_get("total")?,
        date: row.day("date")?,
        notes: row.try_get("notes")?,
        method: row.parsed("method")?,
        shares: Vec::new(),
        items: items
            .into_iter()
            .map(|item| Item {
                name: item.name,
                amount: item.amount,
                people: item.people,
            })
            .collect(),
        tax: row.try_get("tax")?,
        tip: row.try_get("tip")?,
        receipt: row.try_get("receipt_id")?,
        recurrence: row.parsed("recurrence")?,
        next_date: row.maybe_day("next_date")?,
        // The column only takes 1 to 31.
        anchor_day: anchor_day.and_then(|day| i8::try_from(day).ok()),
        created_by: row.try_get("created_by")?,
        updated_by: row.try_get("updated_by")?,
        created_at: row.time("created_at")?,
        updated_at: row.time("updated_at")?,
        deleted_at: row.maybe_time("deleted_at")?,
        comments: row.unsigned("comments")?,
    })
}

/// The columns of an expense's shares, for `unnest`.
#[derive(Default)]
struct ShareColumns {
    people: Vec<Uuid>,
    paid: Vec<i64>,
    owed: Vec<i64>,
    values: Vec<String>,
}

impl From<&[Share]> for ShareColumns {
    fn from(shares: &[Share]) -> Self {
        let mut columns = Self::default();
        for share in shares {
            columns.people.push(share.person);
            columns.paid.push(share.paid);
            columns.owed.push(share.owed);
            columns.values.push(share.value.clone());
        }
        columns
    }
}

/// `text` anywhere, for `ILIKE`.
fn pattern(text: &str) -> String {
    let mut pattern = String::from("%");
    for character in text.chars() {
        if matches!(character, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('%');
    pattern
}

/// Continues `select` with the expenses of `filter`.
fn filtered(select: &str, filter: &ExpenseFilter) -> Result<QueryBuilder<Postgres>, BoxError> {
    let mut arguments = PgArguments::default();
    arguments.add(filter.person)?;
    let mut query = QueryBuilder::with_arguments(select, arguments);
    query.push(" WHERE ").push(visible!());
    if !filter.deleted {
        query.push(" AND e.deleted_at IS NULL");
    }
    if let Some(group) = filter.group {
        query.push(" AND e.group_id = ").push_bind(group);
    }
    if let Some(friend) = filter.friend {
        query
            .push(
                " AND EXISTS (SELECT 1 FROM expense_shares s
                    WHERE s.expense_id = e.id AND s.person_id = $1)
                  AND EXISTS (SELECT 1 FROM expense_shares s
                    WHERE s.expense_id = e.id AND s.person_id = ",
            )
            .push_bind(friend)
            .push(")");
    }
    let text = filter.query.trim();
    if !text.is_empty() {
        query
            .push(" AND (e.description || E'\\n' || e.notes) ILIKE ")
            .push_bind(pattern(text));
    }
    if !filter.category.is_empty() {
        query
            .push(" AND e.category = ")
            .push_bind(filter.category.clone());
    }
    if let Some(kind) = filter.kind {
        query.push(" AND e.kind = ").push_bind(kind.as_str());
    }
    if let Some(from) = filter.from {
        query.push(" AND e.date >= ").push_bind(from.to_sqlx());
    }
    if let Some(to) = filter.to {
        query.push(" AND e.date <= ").push_bind(to.to_sqlx());
    }
    Ok(query)
}

impl SqlxSession {
    async fn with_shares(&mut self, mut expenses: Vec<Expense>) -> DomainResult<Vec<Expense>> {
        if expenses.is_empty() {
            return Ok(expenses);
        }
        let ids: Vec<Uuid> = expenses.iter().map(|expense| expense.id).collect();
        let shares = sqlx::query(
            "SELECT * FROM expense_shares WHERE expense_id = ANY($1) ORDER BY person_id",
        )
        .bind(ids)
        .try_map(|row: PgRow| {
            let share = Share {
                person: row.try_get("person_id")?,
                paid: row.try_get("paid")?,
                owed: row.try_get("owed")?,
                value: row.try_get("value")?,
            };
            Ok((row.try_get::<Uuid, _>("expense_id")?, share))
        })
        .fetch_all(self.db())
        .await
        .map_err(failed("database.expenses.shares.failed"))?;
        let mut by_expense = HashMap::<Uuid, Vec<Share>>::new();
        for (expense, share) in shares {
            by_expense.entry(expense).or_default().push(share);
        }
        for expense in &mut expenses {
            expense.shares = by_expense.remove(&expense.id).unwrap_or_default();
        }
        Ok(expenses)
    }

    async fn with_its_shares(&mut self, expense: Option<Expense>) -> DomainResult<Option<Expense>> {
        let mut expenses = self.with_shares(expense.into_iter().collect()).await?;
        Ok(expenses.pop())
    }
}

#[async_trait]
impl ExpenseRepository for SqlxSession {
    // One statement writes the expense with its shares, which keeps large imports short.
    async fn insert_expense(&mut self, expense: &Expense) -> DomainResult<bool> {
        let shares = ShareColumns::from(expense.shares.as_slice());
        sqlx::query_scalar(
            "WITH created AS (
               INSERT INTO expenses (created_at, updated_at, deleted_at, total, tax, tip, date,
                 next_date, anchor_day, id, group_id, receipt_id, created_by, updated_by, kind,
                 description, category, currency, notes, method, recurrence, items)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $21, $22)
               ON CONFLICT (id) DO NOTHING RETURNING id),
             shares AS (
               INSERT INTO expense_shares (paid, owed, expense_id, person_id, value)
               SELECT s.paid, s.owed, created.id, s.person_id, s.value FROM created,
                 unnest($23::uuid[], $24::bigint[], $25::bigint[], $26::text[])
                   AS s (person_id, paid, owed, value))
             SELECT EXISTS (SELECT 1 FROM created)",
        )
        .bind(expense.created_at.to_sqlx())
        .bind(expense.updated_at.to_sqlx())
        .bind(expense.deleted_at.map(ToSqlx::to_sqlx))
        .bind(expense.total)
        .bind(expense.tax)
        .bind(expense.tip)
        .bind(expense.date.to_sqlx())
        .bind(expense.next_date.map(ToSqlx::to_sqlx))
        .bind(expense.anchor_day.map(i32::from))
        .bind(expense.id)
        .bind(expense.group)
        .bind(expense.receipt)
        .bind(expense.created_by)
        .bind(expense.updated_by)
        .bind(expense.kind.as_str())
        .bind(&expense.description)
        .bind(&expense.category)
        .bind(expense.currency)
        .bind(&expense.notes)
        .bind(expense.method.as_str())
        .bind(expense.recurrence.as_str())
        .bind(saved(&expense.items))
        .bind(shares.people)
        .bind(shares.paid)
        .bind(shares.owed)
        .bind(shares.values)
        .fetch_one(self.db())
        .await
        .map_err(failed("database.expenses.insert.failed"))
    }

    async fn expense(&mut self, id: Uuid) -> DomainResult<Option<Expense>> {
        let expense = sqlx::query(select!("WHERE e.id = $1"))
            .bind(id)
            .try_map(expense)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.expenses.find.failed"))?;
        self.with_its_shares(expense).await
    }

    async fn lock_expense(&mut self, id: Uuid) -> DomainResult<Option<Expense>> {
        let expense = sqlx::query(select!("WHERE e.id = $1 FOR UPDATE OF e"))
            .bind(id)
            .try_map(expense)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.expenses.lock.failed"))?;
        self.with_its_shares(expense).await
    }

    async fn update_expense(&mut self, expense: &Expense) -> DomainResult<()> {
        sqlx::query(
            "UPDATE expenses SET updated_at = $2, deleted_at = $3, total = $4, tax = $5, tip = $6,
               date = $7, next_date = $8, anchor_day = $9, receipt_id = $10, updated_by = $11,
               description = $12, category = $13, currency = $14, notes = $15, method = $16,
               recurrence = $17, items = $18
             WHERE id = $1",
        )
        .bind(expense.id)
        .bind(expense.updated_at.to_sqlx())
        .bind(expense.deleted_at.map(ToSqlx::to_sqlx))
        .bind(expense.total)
        .bind(expense.tax)
        .bind(expense.tip)
        .bind(expense.date.to_sqlx())
        .bind(expense.next_date.map(ToSqlx::to_sqlx))
        .bind(expense.anchor_day.map(i32::from))
        .bind(expense.receipt)
        .bind(expense.updated_by)
        .bind(&expense.description)
        .bind(&expense.category)
        .bind(expense.currency)
        .bind(&expense.notes)
        .bind(expense.method.as_str())
        .bind(expense.recurrence.as_str())
        .bind(saved(&expense.items))
        .execute(self.db())
        .await
        .map_err(failed("database.expenses.update.failed"))?;

        sqlx::query("DELETE FROM expense_shares WHERE expense_id = $1")
            .bind(expense.id)
            .execute(self.db())
            .await
            .map_err(failed("database.expenses.clear-shares.failed"))?;
        let shares = ShareColumns::from(expense.shares.as_slice());
        sqlx::query(
            "INSERT INTO expense_shares (paid, owed, expense_id, person_id, value)
             SELECT s.paid, s.owed, $1, s.person_id, s.value
             FROM unnest($2::uuid[], $3::bigint[], $4::bigint[], $5::text[])
               AS s (person_id, paid, owed, value)",
        )
        .bind(expense.id)
        .bind(shares.people)
        .bind(shares.paid)
        .bind(shares.owed)
        .bind(shares.values)
        .execute(self.db())
        .await
        .map_err(failed("database.expenses.insert-shares.failed"))?;
        Ok(())
    }

    async fn expenses(&mut self, filter: &ExpenseFilter) -> DomainResult<PaginatedResult<Expense>> {
        let invalid = |error| DomainError::internal("database.expenses.filter.failed", error);
        let total = filtered("SELECT count(*) AS total FROM expenses e", filter)
            .map_err(invalid)?
            .build()
            .try_map(|row: PgRow| row.unsigned("total"))
            .fetch_one(self.db())
            .await
            .map_err(failed("database.expenses.count.failed"))?;
        let items = filtered(select!(""), filter)
            .map_err(invalid)?
            .push(" ORDER BY e.date DESC, e.created_at DESC, e.id DESC LIMIT ")
            .push_bind(filter.page.limit.map(i64::from))
            .push(" OFFSET ")
            .push_bind(i64::from(filter.page.offset))
            .build()
            .try_map(expense)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.expenses.list.failed"))?;
        let items = self.with_shares(items).await?;
        Ok(PaginatedResult { items, total })
    }

    async fn expenses_after(
        &mut self,
        group: Uuid,
        last: Option<&Expense>,
        limit: u32,
    ) -> DomainResult<Vec<Expense>> {
        let expenses = sqlx::query(select!(
            "WHERE e.group_id = $1 AND e.deleted_at IS NULL
               AND ($3::date IS NULL OR (e.date, e.created_at, e.id) > ($3, $4, $5))
             ORDER BY e.date, e.created_at, e.id LIMIT $2"
        ))
        .bind(group)
        .bind(i64::from(limit))
        .bind(last.map(|last| last.date.to_sqlx()))
        .bind(last.map(|last| last.created_at.to_sqlx()))
        .bind(last.map(|last| last.id))
        .try_map(expense)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.expenses.list-after.failed"))?;
        self.with_shares(expenses).await
    }

    async fn due_expenses(&mut self, day: Date, limit: u32) -> DomainResult<Vec<Due>> {
        sqlx::query(
            "SELECT id, group_id FROM expenses
             WHERE deleted_at IS NULL AND recurrence <> 'none' AND next_date <= $1
             ORDER BY next_date, id LIMIT $2",
        )
        .bind(day.to_sqlx())
        .bind(i64::from(limit))
        .try_map(|row: PgRow| {
            Ok(Due {
                id: row.try_get("id")?,
                group: row.try_get("group_id")?,
            })
        })
        .fetch_all(self.db())
        .await
        .map_err(failed("database.expenses.due.failed"))
    }

    async fn claim_due(&mut self, id: Uuid, day: Date) -> DomainResult<Option<Expense>> {
        let expense = sqlx::query(select!(
            "WHERE e.id = $1 AND e.deleted_at IS NULL AND e.recurrence <> 'none'
               AND e.next_date <= $2 FOR UPDATE OF e SKIP LOCKED"
        ))
        .bind(id)
        .bind(day.to_sqlx())
        .try_map(expense)
        .fetch_optional(self.db())
        .await
        .map_err(failed("database.expenses.claim.failed"))?;
        self.with_its_shares(expense).await
    }

    async fn end_series(&mut self, id: Uuid, now: Timestamp) -> DomainResult<()> {
        sqlx::query(
            "UPDATE expenses SET updated_at = $2, recurrence = $3, next_date = NULL,
               anchor_day = NULL
             WHERE id = $1",
        )
        .bind(id)
        .bind(now.to_sqlx())
        .bind(Recurrence::None.as_str())
        .execute(self.db())
        .await
        .map_err(failed("database.expenses.end-series.failed"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_literally() {
        assert_eq!(pattern(r"50%_\"), r"%50\%\_\\%");
    }
}
