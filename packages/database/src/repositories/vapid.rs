use fairshare_core::DomainResult;

use crate::repositories::row::failed;
use crate::types::DbPool;

/// Saves `candidate` as this server's Web Push key unless there is one, and returns the one it
/// has. Servers that start at the same time agree on one.
pub async fn ensure_vapid_key(pool: &DbPool, candidate: &[u8]) -> DomainResult<Vec<u8>> {
    sqlx::query("INSERT INTO vapid_keys (private_key) VALUES ($1) ON CONFLICT (id) DO NOTHING")
        .bind(candidate)
        .execute(pool)
        .await
        .map_err(failed("database.vapid.save.failed"))?;
    sqlx::query_scalar("SELECT private_key FROM vapid_keys")
        .fetch_one(pool)
        .await
        .map_err(failed("database.vapid.find.failed"))
}
