use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::invite::model::Invite;
use crate::shared::errors::DomainResult;

#[async_trait]
pub trait InviteRepository {
    async fn insert_invite(&mut self, invite: &Invite) -> DomainResult<()>;
    async fn invite_by_hash(&mut self, hash: &[u8; 32]) -> DomainResult<Option<Invite>>;
    /// The group's links that have not expired, newest first.
    async fn invites(&mut self, group: Uuid, now: Timestamp) -> DomainResult<Vec<Invite>>;
    /// `false` when the group has no such link.
    async fn delete_invite(&mut self, group: Uuid, id: Uuid) -> DomainResult<bool>;
    async fn purge_invites(&mut self, now: Timestamp) -> DomainResult<()>;
}
