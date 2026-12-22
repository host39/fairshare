use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::sealed::model::{File, Invitation, Member, Record, Space};
use crate::shared::errors::DomainResult;

#[async_trait]
pub trait SealedRepository {
    /// `false`, and nothing saved, when the id is taken.
    async fn insert_space(&mut self, space: &Space) -> DomainResult<bool>;
    async fn space(&mut self, id: Uuid) -> DomainResult<Option<Space>>;
    /// The space, with nobody else able to change it until the transaction ends.
    async fn lock_space(&mut self, id: Uuid) -> DomainResult<Option<Space>>;
    async fn update_space(&mut self, space: &Space) -> DomainResult<()>;
    /// Deletes the space with its records, people and links. Its files stay for the clean-up.
    async fn delete_space(&mut self, id: Uuid) -> DomainResult<()>;
    /// The account's own space and the groups it said yes to.
    async fn spaces(&mut self, account: Uuid) -> DomainResult<Vec<Space>>;
    /// Groups that nobody is left in.
    async fn abandoned_spaces(&mut self, limit: u32) -> DomainResult<Vec<Uuid>>;

    async fn records(&mut self, space: Uuid, ids: &[Uuid]) -> DomainResult<Vec<Record>>;
    /// Up to `limit` records that changed after `revision`, in that order.
    async fn records_after(
        &mut self,
        space: Uuid,
        revision: i64,
        limit: usize,
    ) -> DomainResult<Vec<Record>>;
    async fn save_records(&mut self, records: &[Record]) -> DomainResult<()>;

    /// `false`, and nothing saved, when the id is taken.
    async fn insert_file(&mut self, file: &File) -> DomainResult<bool>;
    async fn file(&mut self, space: Uuid, id: Uuid) -> DomainResult<Option<File>>;
    /// Files whose space is gone.
    async fn orphaned_files(&mut self, limit: u32) -> DomainResult<Vec<File>>;
    async fn delete_file(&mut self, id: Uuid) -> DomainResult<()>;

    /// Changes nothing when they are in it already.
    async fn insert_member(&mut self, member: Member) -> DomainResult<()>;
    async fn members(&mut self, space: Uuid) -> DomainResult<Vec<Member>>;
    /// `false` when they were not in it.
    async fn delete_member(&mut self, space: Uuid, account: Uuid) -> DomainResult<bool>;

    /// Replaces the link its creator made before.
    async fn insert_invitation(&mut self, invitation: &Invitation) -> DomainResult<()>;
    async fn invitation(&mut self, hash: &[u8; 32]) -> DomainResult<Option<Invitation>>;
    async fn delete_invitations(&mut self, space: Uuid) -> DomainResult<()>;
    async fn purge_invitations(&mut self, now: Timestamp) -> DomainResult<()>;
}
