use std::collections::HashSet;

use async_trait::async_trait;
use uuid::Uuid;

use crate::shared::errors::DomainResult;

/// The sign-in accounts behind people, which the authentication library owns.
#[async_trait]
pub trait Accounts: Send + Sync {
    /// Those of `accounts` that may sign in now: not disabled, deleted, or waiting for approval.
    async fn active(&self, accounts: &[Uuid]) -> DomainResult<HashSet<Uuid>>;
    /// Lets a waiting account in.
    async fn approve(&self, account: Uuid) -> DomainResult<()>;
    /// Removes a waiting account, so its email address can ask again.
    async fn reject(&self, account: Uuid) -> DomainResult<()>;
    /// Those of `accounts` that are administrators or managers and may sign in now.
    async fn staff(&self, accounts: &[Uuid]) -> DomainResult<HashSet<Uuid>>;
}
