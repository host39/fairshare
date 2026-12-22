use async_trait::async_trait;
use uuid::Uuid;

use crate::shared::errors::DomainResult;

#[async_trait]
pub trait FriendRepository {
    /// Makes two people friends. Changes nothing when they are already.
    async fn add_friend(&mut self, a: Uuid, b: Uuid) -> DomainResult<()>;
    /// `false` when the two were not friends.
    async fn remove_friend(&mut self, a: Uuid, b: Uuid) -> DomainResult<bool>;
    /// The friends of `person` and everyone they share a group with.
    async fn connections(&mut self, person: Uuid) -> DomainResult<Vec<Uuid>>;
    /// Whether two people are friends or share a group.
    async fn connected(&mut self, a: Uuid, b: Uuid) -> DomainResult<bool>;
    /// Waits until nobody else holds the connection between two people, and holds it alone until
    /// the transaction ends.
    async fn lock_connection(&mut self, a: Uuid, b: Uuid) -> DomainResult<()>;
    /// Keeps the connection between two people as it is until the transaction ends.
    async fn hold_connection(&mut self, a: Uuid, b: Uuid) -> DomainResult<()>;
}
