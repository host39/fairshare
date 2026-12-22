use uuid::Uuid;

use crate::domains::expense::category::is_custom;
use crate::domains::expense::model::{Expense, Share};
use crate::domains::group::Group;
use crate::ports::store::Work;
use crate::shared::errors::{DomainError, DomainResult};

/// An expense someone may see, and its group while they belong to it.
pub struct Seen {
    pub expense: Expense,
    pub group: Option<Group>,
}

/// Whether `actor` may see `expense`. Someone who left a group keeps seeing the expenses they
/// were part of. The database filters lists by the same rule, so the two change together.
fn can_read(actor: Uuid, expense: &Expense, member: bool) -> bool {
    member || expense.involves(actor)
}

/// Whether `actor` may change, delete, restore or comment on `expense`. Outside groups everyone
/// in it may. Inside a group only current members may, since a change moves the balances of
/// everyone still there.
fn can_write(actor: Uuid, expense: &Expense, member: bool) -> bool {
    match expense.group {
        Some(_) => member,
        None => expense.involves(actor),
    }
}

/// The expense, if `actor` may see it.
pub async fn load(work: &mut Work, actor: Uuid, id: Uuid) -> DomainResult<Seen> {
    let expense = work.db.expense(id).await?.ok_or_else(missing)?;
    let group = match expense.group {
        Some(group) => work.db.group(group).await?,
        None => None,
    };
    seen(actor, expense, group)
}

/// [`load`] for a change: `actor` must be allowed to make it, and the expense and the group's
/// members stay as they are until the transaction ends. The group is held first, the order in
/// which deleting a group locks the two, so they cannot deadlock.
pub async fn load_for_change(work: &mut Work, actor: Uuid, id: Uuid) -> DomainResult<Seen> {
    let expense = work.db.expense(id).await?.ok_or_else(missing)?;
    let group = match expense.group {
        Some(group) => work.db.hold_group(group).await?,
        None => None,
    };
    let expense = work.db.lock_expense(id).await?.ok_or_else(missing)?;
    let seen = seen(actor, expense, group)?;
    if !can_write(actor, &seen.expense, seen.group.is_some()) {
        return Err(missing());
    }
    Ok(seen)
}

fn seen(actor: Uuid, expense: Expense, group: Option<Group>) -> DomainResult<Seen> {
    let group = group.filter(|group| group.has(actor));
    if !can_read(actor, &expense, group.is_some()) {
        return Err(missing());
    }
    Ok(Seen { expense, group })
}

fn missing() -> DomainError {
    DomainError::not_found("Expense")
}

/// Checks that `actor` may book an expense between these people, and returns its group. Everyone
/// stays a member, or connected, until the transaction ends.
pub async fn authorize(
    work: &mut Work,
    actor: Uuid,
    group: Option<Uuid>,
    shares: &[Share],
) -> DomainResult<Option<Group>> {
    let refuse = |message| Err(DomainError::invalid("splits", message));
    if let Some(id) = group {
        let group = work
            .db
            .hold_group(id)
            .await?
            .filter(|group| group.has(actor))
            .ok_or_else(|| DomainError::invalid("groupId", "Group not found."))?;
        if !all_members(&group, shares) {
            return refuse("Everyone in the expense must be a member of the group.");
        }
        return Ok(Some(group));
    }
    if !connected(work, actor, shares).await? {
        return refuse("You can only split non-group expenses with friends.");
    }
    if !linked(work, shares).await? {
        return refuse(
            "Outside a group, everyone who owes money must be friends with the people they owe it to.",
        );
    }
    if shares.iter().all(|share| share.person != actor) {
        return refuse("You must be part of an expense outside a group.");
    }
    Ok(None)
}

/// Checks that `actor` may put `receipt` on an expense: they uploaded it, or it is there already.
pub async fn authorize_receipt(
    work: &mut Work,
    actor: Uuid,
    receipt: Option<Uuid>,
    kept: Option<Uuid>,
) -> DomainResult<()> {
    if let Some(id) = receipt
        && receipt != kept
        && !work.db.hold_receipt(id, actor).await?
    {
        return Err(DomainError::invalid("receiptId", "Receipt not found."));
    }
    Ok(())
}

/// Checks that `actor` may file an expense under `category`: a built-in one, one of their own, or
/// the one it has already, so an edit never fails over someone else's or a deleted category.
pub async fn authorize_category(
    work: &mut Work,
    actor: Uuid,
    category: &str,
    kept: Option<&str>,
) -> DomainResult<()> {
    if !is_custom(category) || kept == Some(category) {
        return Ok(());
    }
    let usable = work
        .db
        .category(category)
        .await?
        .is_some_and(|category| category.owner == Some(actor) && category.deleted_at.is_none());
    if usable {
        Ok(())
    } else {
        Err(DomainError::invalid("category", "Unknown category."))
    }
}

pub fn all_members(group: &Group, shares: &[Share]) -> bool {
    shares.iter().all(|share| group.has(share.person))
}

/// Whether `actor` is connected to everyone in `shares`.
pub async fn connected(work: &mut Work, actor: Uuid, shares: &[Share]) -> DomainResult<bool> {
    for share in shares {
        if share.person != actor && !pair(work, actor, share.person).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether everyone who owes something is connected to everyone who gets money back: the pairs an
/// expense outside groups leaves owing each other.
pub async fn linked(work: &mut Work, shares: &[Share]) -> DomainResult<bool> {
    for creditor in shares.iter().filter(|share| share.net() > 0) {
        for debtor in shares.iter().filter(|share| share.net() < 0) {
            if !pair(work, creditor.person, debtor.person).await? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether two people are connected, and keeps them so until the transaction ends.
async fn pair(work: &mut Work, a: Uuid, b: Uuid) -> DomainResult<bool> {
    work.db.hold_connection(a, b).await?;
    work.db.connected(a, b).await
}
