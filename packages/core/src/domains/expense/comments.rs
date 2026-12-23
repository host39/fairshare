use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::activity::{self, Data};
use crate::domains::expense::access::{self, Seen};
use crate::domains::expense::service::{ExpenseService, record};
use crate::domains::person::{self, Person};
use crate::ports::store::Work;
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::text;
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// How many comments one expense can hold. Everyone in the group loads them with it.
pub const MAX_COMMENTS: u64 = 500;
const MAX_BODY: usize = 2000;
/// How much of a comment the feed shows.
const EXCERPT: usize = 140;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Comment {
    pub id: Uuid,
    pub expense: Uuid,
    pub person: Uuid,
    pub body: String,
    pub created_at: Timestamp,
}

impl ExpenseService {
    /// The comments on an expense, the oldest first, each with its author.
    pub async fn comments(
        &self,
        actor: Uuid,
        id: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<(Comment, Person)>> {
        let mut work = self.runtime.begin().await?;
        access::load(&mut work, actor, id).await?;
        let page = work.db.comments(id, page).await?;
        let authors: Vec<Uuid> = page.items.iter().map(|comment| comment.person).collect();
        let people = person::index(&mut work, &authors).await?;
        let items = page.items.into_iter().filter_map(|comment| {
            let author = people.get(&comment.person)?.clone();
            Some((comment, author))
        });
        Ok(PaginatedResult {
            items: items.collect(),
            total: page.total,
        })
    }

    pub async fn comment(
        &self,
        actor: Uuid,
        id: Uuid,
        body: &str,
    ) -> DomainResult<(Comment, Person)> {
        let mut work = self.runtime.begin().await?;
        // Locked, so comments posted at the same time cannot pass the limit together.
        let Seen { expense, group } = access::load_for_change(&mut work, actor, id).await?;
        let body = checked(body)?;
        let first = PaginationOptions {
            limit: Some(1),
            offset: 0,
        };
        if work.db.comments(id, first).await?.total >= MAX_COMMENTS {
            return Err(DomainError::conflict(format!(
                "This expense already has {MAX_COMMENTS} comments, the most one expense can hold."
            )));
        }
        let comment = Comment {
            id: Uuid::new_v4(),
            expense: id,
            person: actor,
            body: body.to_owned(),
            created_at: work.now,
        };
        work.db.insert_comment(&comment).await?;
        let excerpt =
            Data::from_iter([("comment".to_owned(), text::excerpt(body, EXCERPT).into())]);
        let kind = activity::Kind::CommentCreated;
        record(&mut work, actor, kind, &expense, group.as_ref(), excerpt).await?;
        let author = person::find(&mut work, actor).await?;
        work.commit().await?;
        Ok((comment, author))
    }

    /// Removes the actor's own comment.
    pub async fn delete_comment(&self, actor: Uuid, id: Uuid) -> DomainResult<()> {
        let missing = || DomainError::not_found("Comment");
        let mut work = self.runtime.begin().await?;
        let comment = work.db.comment(id).await?.ok_or_else(missing)?;
        match access::load(&mut work, actor, comment.expense).await {
            Err(error) if error.is_not_found() => return Err(missing()),
            seen => seen?,
        };
        if comment.person != actor {
            return Err(DomainError::forbidden(
                "You can only delete your own comments.",
            ));
        }
        work.db.delete_comment(id).await?;
        work.commit().await
    }
}

fn checked(body: &str) -> DomainResult<&str> {
    let body = body.trim();
    if body.is_empty() {
        return Err(DomainError::invalid("body", "Write a comment first."));
    }
    if text::length(body) > MAX_BODY {
        return Err(DomainError::invalid(
            "body",
            "Comments are limited to 2000 characters.",
        ));
    }
    Ok(body)
}

/// Adds a comment written before, for an import. Adding one twice changes nothing. The words of
/// someone else with an account are refused, because only they can vouch for them.
pub(crate) async fn restore_comment(
    work: &mut Work,
    actor: Uuid,
    mut comment: Comment,
) -> DomainResult<()> {
    access::load(work, actor, comment.expense).await?;
    checked(&comment.body)?
        .to_owned()
        .clone_into(&mut comment.body);
    comment.created_at = comment.created_at.min(work.now);
    match work.db.comment(comment.id).await? {
        Some(saved) if saved.expense == comment.expense => Ok(()),
        Some(_) => Err(DomainError::taken()),
        None => {
            access::load_for_change(work, actor, comment.expense).await?;
            let author = person::find(work, comment.person).await?;
            if author.id != actor && author.account_id.is_some() {
                return Err(DomainError::invalid(
                    "userId",
                    format!("Only {} can add their own comments.", author.name),
                ));
            }
            work.db.insert_comment(&comment).await
        }
    }
}
