use fairshare_core::DomainResult;
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::PgConnection;

use crate::repositories::row::failed;

/// Uses one unit of `key`, in a new window until `ends` when the last one is over.
pub(crate) async fn take(
    db: &mut PgConnection,
    key: &str,
    limit: u32,
    now: Timestamp,
    ends: Timestamp,
) -> DomainResult<bool> {
    if limit == 0 {
        return Ok(false);
    }
    let taken = sqlx::query(
        "INSERT INTO quotas (ends_at, used, key) VALUES ($2, 1, $1)
         ON CONFLICT (key) DO UPDATE SET
           used = CASE WHEN quotas.ends_at <= $3 THEN 1 ELSE quotas.used + 1 END,
           ends_at = CASE WHEN quotas.ends_at <= $3 THEN EXCLUDED.ends_at ELSE quotas.ends_at END
         WHERE quotas.ends_at <= $3 OR quotas.used < $4",
    )
    .bind(key)
    .bind(ends.to_sqlx())
    .bind(now.to_sqlx())
    .bind(i64::from(limit))
    .execute(db)
    .await
    .map_err(failed("database.quotas.take.failed"))?;
    Ok(taken.rows_affected() == 1)
}

pub(crate) async fn purge(db: &mut PgConnection, now: Timestamp) -> DomainResult<()> {
    sqlx::query("DELETE FROM quotas WHERE ends_at <= $1")
        .bind(now.to_sqlx())
        .execute(db)
        .await
        .map_err(failed("database.quotas.purge.failed"))?;
    Ok(())
}
