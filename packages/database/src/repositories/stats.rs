use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::stats::{MemberSpend, MonthSpend, Spending, StatsRepository};
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::repositories::row::failed;
use crate::repositories::session::SqlxSession;

/// The amounts to add up: whole expenses in a group (`$2`), otherwise the part person `$1` owes
/// of everything they share.
macro_rules! spending {
    () => {
        "(SELECT e.category, e.date, CASE WHEN $2::uuid IS NULL THEN s.owed ELSE e.total END AS amount
            FROM expenses e
            LEFT JOIN expense_shares s ON s.expense_id = e.id AND s.person_id = $1
            WHERE e.kind = 'expense' AND e.deleted_at IS NULL AND e.currency = $3
              AND e.date BETWEEN $4 AND $5
              AND CASE WHEN $2::uuid IS NULL THEN s.owed > 0 ELSE e.group_id = $2 END) spending"
    };
}

#[async_trait]
impl StatsRepository for SqlxSession {
    async fn category_spending(&mut self, query: Spending) -> DomainResult<Vec<(String, i64)>> {
        sqlx::query_as(concat!(
            "SELECT category, sum(amount)::bigint FROM ",
            spending!(),
            " GROUP BY category ORDER BY 2 DESC, 1"
        ))
        .bind(query.person)
        .bind(query.group)
        .bind(query.currency)
        .bind(query.from.to_sqlx())
        .bind(query.to.to_sqlx())
        .fetch_all(self.db())
        .await
        .map_err(failed("database.stats.categories.failed"))
    }

    async fn month_spending(&mut self, query: Spending) -> DomainResult<Vec<MonthSpend>> {
        sqlx::query(concat!(
            "SELECT to_char(date, 'YYYY-MM') AS month, sum(amount)::bigint AS amount FROM ",
            spending!(),
            " GROUP BY 1 ORDER BY 1"
        ))
        .bind(query.person)
        .bind(query.group)
        .bind(query.currency)
        .bind(query.from.to_sqlx())
        .bind(query.to.to_sqlx())
        .try_map(|row: PgRow| {
            Ok(MonthSpend {
                month: row.try_get("month")?,
                amount: row.try_get("amount")?,
            })
        })
        .fetch_all(self.db())
        .await
        .map_err(failed("database.stats.months.failed"))
    }

    async fn member_spending(&mut self, query: Spending) -> DomainResult<Vec<MemberSpend>> {
        sqlx::query(
            "SELECT s.person_id, sum(s.paid)::bigint AS paid, sum(s.owed)::bigint AS owed
             FROM expenses e JOIN expense_shares s ON s.expense_id = e.id
             WHERE e.group_id = $1 AND e.kind = 'expense' AND e.deleted_at IS NULL
               AND e.currency = $2 AND e.date BETWEEN $3 AND $4
             GROUP BY s.person_id ORDER BY paid DESC, s.person_id",
        )
        .bind(query.group)
        .bind(query.currency)
        .bind(query.from.to_sqlx())
        .bind(query.to.to_sqlx())
        .try_map(|row: PgRow| {
            Ok(MemberSpend {
                person: row.try_get("person_id")?,
                paid: row.try_get("paid")?,
                owed: row.try_get("owed")?,
            })
        })
        .fetch_all(self.db())
        .await
        .map_err(failed("database.stats.members.failed"))
    }
}
