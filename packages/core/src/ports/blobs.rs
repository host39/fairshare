use async_trait::async_trait;

use crate::shared::errors::DomainResult;

/// Stores binary objects such as receipt images.
#[async_trait]
pub trait BlobStore: Send + Sync {
    /// Stores `data` under `key`, replacing what was there.
    async fn put(&self, key: &str, data: Vec<u8>, content_type: &str) -> DomainResult<()>;
    /// `None` when nothing is stored under `key`.
    async fn get(&self, key: &str) -> DomainResult<Option<Vec<u8>>>;
    /// Succeeds when nothing is stored under `key`.
    async fn delete(&self, key: &str) -> DomainResult<()>;
}
