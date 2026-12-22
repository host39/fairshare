use async_trait::async_trait;
use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::signup::policy::Settings;
use crate::domains::signup::request::{JoinRequest, Status};
use crate::shared::errors::DomainResult;
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// The requests nobody has decided yet.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Waiting {
    pub count: u64,
    pub latest: Option<Timestamp>,
}

#[async_trait]
pub trait SignupRepository {
    /// `None` until an administrator chooses their own.
    async fn signup_settings(&mut self) -> DomainResult<Option<Settings>>;
    async fn save_signup_settings(&mut self, settings: &Settings) -> DomainResult<()>;
    /// `false`, and nothing saved, when the account asked already.
    async fn insert_join_request(&mut self, request: &JoinRequest) -> DomainResult<bool>;
    /// The request, locked for a decision.
    async fn lock_join_request(&mut self, id: Uuid) -> DomainResult<Option<JoinRequest>>;
    async fn join_request_of(&mut self, account: Uuid) -> DomainResult<Option<JoinRequest>>;
    async fn update_join_request(&mut self, request: &JoinRequest) -> DomainResult<()>;
    /// Newest first.
    async fn join_requests(
        &mut self,
        status: Status,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<JoinRequest>>;
    /// Holds the queue until the transaction ends, so requests at the same time count each other.
    async fn waiting_requests(&mut self) -> DomainResult<Waiting>;
    /// Forgets undecided requests from before `cutoff`.
    async fn purge_join_requests(&mut self, cutoff: Timestamp) -> DomainResult<()>;
}
