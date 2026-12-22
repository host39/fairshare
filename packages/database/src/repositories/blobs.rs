use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::ports::blobs::BlobStore;

use crate::repositories::row::failed;
use crate::types::DbPool;

/// Keeps binary objects in the database, for hosts without a disk or bucket.
#[derive(Clone)]
pub struct SqlxBlobStore {
    pool: DbPool,
}

impl SqlxBlobStore {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl BlobStore for SqlxBlobStore {
    async fn put(&self, key: &str, data: Vec<u8>, _content_type: &str) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO blobs (key, data) VALUES ($1, $2)
             ON CONFLICT (key) DO UPDATE SET data = EXCLUDED.data",
        )
        .bind(key)
        .bind(data)
        .execute(&self.pool)
        .await
        .map_err(failed("database.blobs.put.failed"))?;
        Ok(())
    }

    async fn get(&self, key: &str) -> DomainResult<Option<Vec<u8>>> {
        sqlx::query_scalar("SELECT data FROM blobs WHERE key = $1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(failed("database.blobs.get.failed"))
    }

    async fn delete(&self, key: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM blobs WHERE key = $1")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(failed("database.blobs.delete.failed"))?;
        Ok(())
    }
}
