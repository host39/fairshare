use async_trait::async_trait;
use jiff::Timestamp;
use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::expense::comments::Comment;
use crate::domains::expense::model::{Expense, Kind};
use crate::shared::errors::DomainResult;
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// Narrows a list of expenses. It only ever holds what `person` may see: the expenses of their
/// groups and any they take part in, the rule `access::can_read` states.
#[derive(Clone, Debug)]
pub struct ExpenseFilter {
    pub person: Uuid,
    pub group: Option<Uuid>,
    /// Someone else who takes part.
    pub friend: Option<Uuid>,
    /// Text in the description or notes.
    pub query: String,
    pub category: String,
    pub kind: Option<Kind>,
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub deleted: bool,
    pub page: PaginationOptions,
}

/// A recurring expense that should repeat.
#[derive(Clone, Copy, Debug)]
pub struct Due {
    pub id: Uuid,
    pub group: Option<Uuid>,
}

#[async_trait]
pub trait ExpenseRepository {
    /// `false`, and nothing saved, when the id is taken.
    async fn insert_expense(&mut self, expense: &Expense) -> DomainResult<bool>;
    /// The expense, also when it is deleted.
    async fn expense(&mut self, id: Uuid) -> DomainResult<Option<Expense>>;
    /// [`expense`](Self::expense), with nobody else able to change it until the transaction ends.
    async fn lock_expense(&mut self, id: Uuid) -> DomainResult<Option<Expense>>;
    async fn update_expense(&mut self, expense: &Expense) -> DomainResult<()>;
    /// The latest date first.
    async fn expenses(&mut self, filter: &ExpenseFilter) -> DomainResult<PaginatedResult<Expense>>;
    /// Up to `limit` expenses of a group that follow `last`, without deleted ones, the oldest
    /// first by date, then creation, then id.
    async fn expenses_after(
        &mut self,
        group: Uuid,
        last: Option<&Expense>,
        limit: u32,
    ) -> DomainResult<Vec<Expense>>;
    /// Recurring expenses whose next date is `day` or earlier.
    async fn due_expenses(&mut self, day: Date, limit: u32) -> DomainResult<Vec<Due>>;
    /// Locks a recurring expense that is still due on `day`. `None` when it is not, or when
    /// another transaction holds it.
    async fn claim_due(&mut self, id: Uuid, day: Date) -> DomainResult<Option<Expense>>;
    /// Stops the expense from repeating and changes nothing else.
    async fn end_series(&mut self, id: Uuid, now: Timestamp) -> DomainResult<()>;
}

#[async_trait]
pub trait CommentRepository {
    async fn insert_comment(&mut self, comment: &Comment) -> DomainResult<()>;
    async fn comment(&mut self, id: Uuid) -> DomainResult<Option<Comment>>;
    /// The oldest first.
    async fn comments(
        &mut self,
        expense: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Comment>>;
    async fn delete_comment(&mut self, id: Uuid) -> DomainResult<()>;
}
