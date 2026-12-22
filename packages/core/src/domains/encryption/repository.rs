use async_trait::async_trait;
use uuid::Uuid;

use crate::shared::errors::DomainResult;

/// Everything readable that is only one person's: their groups and the expenses outside groups
/// that no other account takes part in.
#[async_trait]
pub trait EncryptionRepository {
    /// Keeps it as it is until the transaction ends.
    async fn lock_ledger(&mut self, person: Uuid) -> DomainResult<()>;
    /// Changes whenever anything that `person` can see in it changes.
    async fn fingerprint(&mut self, person: Uuid) -> DomainResult<String>;
    /// Other people with an account in the groups of `person`.
    async fn companions(&mut self, person: Uuid) -> DomainResult<Vec<Uuid>>;
    /// Deletes it, with the friendships of `person` and the people nobody else knows. Pictures go
    /// with the next clean-up of receipts.
    async fn erase_ledger(&mut self, person: Uuid) -> DomainResult<()>;
    async fn set_encrypted(&mut self, person: Uuid, is_encrypted: bool) -> DomainResult<()>;
}
