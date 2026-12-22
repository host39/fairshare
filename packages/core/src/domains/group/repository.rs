use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::group::model::Group;
use crate::shared::errors::DomainResult;

#[async_trait]
pub trait GroupRepository {
    /// `false`, and nothing saved, when the id is taken. Members are added on their own.
    async fn insert_group(&mut self, group: &Group) -> DomainResult<bool>;
    async fn group(&mut self, id: Uuid) -> DomainResult<Option<Group>>;
    /// The group, with nobody else able to change it, its members or its expenses until the
    /// transaction ends.
    async fn lock_group(&mut self, id: Uuid) -> DomainResult<Option<Group>>;
    /// The group, whose members stay as they are until the transaction ends. Many transactions
    /// can hold a group at once.
    async fn hold_group(&mut self, id: Uuid) -> DomainResult<Option<Group>>;
    async fn update_group(&mut self, group: &Group) -> DomainResult<()>;
    async fn delete_group(&mut self, id: Uuid) -> DomainResult<()>;
    /// The groups `person` belongs to, the latest changed first.
    async fn groups_of(&mut self, person: Uuid, archived: bool) -> DomainResult<Vec<Group>>;
    /// How many groups `person` belongs to. Holds the count until the transaction ends, so groups
    /// joined at the same time count each other.
    async fn joined_groups(&mut self, person: Uuid) -> DomainResult<u32>;
    async fn add_member(&mut self, group: Uuid, person: Uuid, now: Timestamp) -> DomainResult<()>;
    async fn remove_member(
        &mut self,
        group: Uuid,
        person: Uuid,
        now: Timestamp,
    ) -> DomainResult<()>;
}
