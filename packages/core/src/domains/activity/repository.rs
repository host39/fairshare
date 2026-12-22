use async_trait::async_trait;
use uuid::Uuid;

use crate::domains::activity::model::Activity;
use crate::shared::errors::DomainResult;
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// Narrows the feed of `person`: what they are involved in and what happens in their groups.
#[derive(Clone, Copy, Debug)]
pub struct ActivityFilter {
    pub person: Uuid,
    pub group: Option<Uuid>,
    pub expense: Option<Uuid>,
    pub page: PaginationOptions,
}

#[async_trait]
pub trait ActivityRepository {
    async fn insert_activity(&mut self, activity: &Activity) -> DomainResult<()>;
    /// Newest first.
    async fn activities(
        &mut self,
        filter: ActivityFilter,
    ) -> DomainResult<PaginatedResult<Activity>>;
}
