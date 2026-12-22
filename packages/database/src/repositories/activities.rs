use async_trait::async_trait;
use fairshare_core::domains::activity::{Activity, ActivityFilter, ActivityRepository, Event};
use fairshare_core::{DomainResult, PaginatedResult};
use jiff_sqlx::ToSqlx;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder, Row};

use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

fn activity(row: PgRow) -> sqlx::Result<Activity> {
    Ok(Activity {
        id: row.try_get("id")?,
        event: Event {
            actor: row.try_get("actor_id")?,
            kind: row.parsed("kind")?,
            group: row.try_get("group_id")?,
            expense: row.try_get("expense_id")?,
            involved: row.try_get("involved")?,
            data: row.json("data")?,
        },
        created_at: row.time("created_at")?,
    })
}

/// Continues `select` with the entries of `filter`.
fn filtered(select: &str, filter: ActivityFilter) -> QueryBuilder<Postgres> {
    let mut query = QueryBuilder::new(select);
    query
        .push(" FROM activities WHERE involved @> ARRAY[")
        .push_bind(filter.person)
        .push("]::uuid[]");
    if let Some(group) = filter.group {
        query.push(" AND group_id = ").push_bind(group);
    }
    if let Some(expense) = filter.expense {
        query.push(" AND expense_id = ").push_bind(expense);
    }
    query
}

#[async_trait]
impl ActivityRepository for SqlxSession {
    async fn insert_activity(&mut self, activity: &Activity) -> DomainResult<()> {
        let event = &activity.event;
        sqlx::query(
            "INSERT INTO activities (created_at, id, actor_id, group_id, expense_id, kind,
               involved, data)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(activity.created_at.to_sqlx())
        .bind(activity.id)
        .bind(event.actor)
        .bind(event.group)
        .bind(event.expense)
        .bind(event.kind.as_str())
        .bind(&event.involved)
        .bind(Json(&event.data))
        .execute(self.db())
        .await
        .map_err(failed("database.activities.insert.failed"))?;
        Ok(())
    }

    async fn activities(
        &mut self,
        filter: ActivityFilter,
    ) -> DomainResult<PaginatedResult<Activity>> {
        let total = filtered("SELECT count(*) AS total", filter)
            .build()
            .try_map(|row: PgRow| row.unsigned("total"))
            .fetch_one(self.db())
            .await
            .map_err(failed("database.activities.count.failed"))?;
        let items = filtered("SELECT *", filter)
            .push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(filter.page.limit.map(i64::from))
            .push(" OFFSET ")
            .push_bind(i64::from(filter.page.offset))
            .build()
            .try_map(activity)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.activities.list.failed"))?;
        Ok(PaginatedResult { items, total })
    }
}
