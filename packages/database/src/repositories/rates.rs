use std::collections::BTreeMap;

use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::rates::{RateRepository, RateTable};
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use sqlx::types::Json;

use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

/// `None` when the row no longer has a usable rate.
fn table(row: PgRow) -> sqlx::Result<Option<RateTable>> {
    let rates: BTreeMap<String, String> = row.json("rates")?;
    let rates = rates
        .iter()
        .map(|(code, rate)| (code.as_str(), rate.as_str()));
    Ok(RateTable::new(
        row.try_get("base")?,
        rates,
        Some(row.time("published_at")?),
        row.time("fetched_at")?,
    ))
}

#[async_trait]
impl RateRepository for SqlxSession {
    async fn rate_table(&mut self) -> DomainResult<Option<RateTable>> {
        let saved = sqlx::query("SELECT * FROM exchange_rates")
            .try_map(table)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.rates.find.failed"))?;
        Ok(saved.flatten())
    }

    async fn save_rate_table(&mut self, table: &RateTable) -> DomainResult<()> {
        let rates: BTreeMap<&str, String> = table
            .rates
            .iter()
            .map(|(code, rate)| (*code, rate.to_string()))
            .collect();
        sqlx::query(
            "INSERT INTO exchange_rates (published_at, fetched_at, base, rates)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET published_at = EXCLUDED.published_at,
               fetched_at = EXCLUDED.fetched_at, base = EXCLUDED.base, rates = EXCLUDED.rates",
        )
        .bind(table.published.to_sqlx())
        .bind(table.fetched.to_sqlx())
        .bind(table.base)
        .bind(Json(rates))
        .execute(self.db())
        .await
        .map_err(failed("database.rates.save.failed"))?;
        Ok(())
    }
}
