use uuid::Uuid;

use crate::domains::activity::{self, Data, Event};
use crate::domains::expense::access::{
    self, Seen, authorize, authorize_category, authorize_receipt,
};
use crate::domains::expense::model::{Expense, Kind};
use crate::domains::expense::payment::{PaymentInput, payment, repayment};
use crate::domains::expense::repository::ExpenseFilter;
use crate::domains::expense::split::{ExpenseInput, Normalized, normalize};
use crate::domains::group::{self, Group};
use crate::domains::person;
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money;
use crate::shared::types::PaginatedResult;

#[derive(Clone)]
pub struct ExpenseService {
    pub(crate) runtime: Runtime,
}

impl ExpenseService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    pub async fn create(&self, actor: Uuid, input: ExpenseInput) -> DomainResult<Expense> {
        let mut work = self.runtime.begin().await?;
        let expense = create(&mut work, actor, input).await?;
        work.commit().await?;
        Ok(expense)
    }

    pub async fn record_payment(&self, actor: Uuid, input: PaymentInput) -> DomainResult<Expense> {
        let mut work = self.runtime.begin().await?;
        let expense = record_payment(&mut work, actor, input).await?;
        work.commit().await?;
        Ok(expense)
    }

    pub async fn get(&self, actor: Uuid, id: Uuid) -> DomainResult<Expense> {
        let mut work = self.runtime.begin().await?;
        Ok(access::load(&mut work, actor, id).await?.expense)
    }

    pub async fn list(&self, filter: &ExpenseFilter) -> DomainResult<PaginatedResult<Expense>> {
        let mut work = self.runtime.begin().await?;
        if let Some(group) = filter.group {
            group::member(&mut work, filter.person, group).await?;
        }
        work.db.expenses(filter).await
    }

    /// Replaces an expense. Its group stays the same.
    pub async fn update(
        &self,
        actor: Uuid,
        id: Uuid,
        input: ExpenseInput,
    ) -> DomainResult<Expense> {
        let mut work = self.runtime.begin().await?;
        let Seen { mut expense, group } = access::load_for_change(&mut work, actor, id).await?;
        if expense.deleted_at.is_some() {
            return Err(DomainError::conflict(
                "Restore the expense before editing it.",
            ));
        }
        let stale = input
            .updated_at
            .is_some_and(|version| version != expense.updated_at);
        let content = edited(&expense, input, &work);
        if stale {
            // An edit that arrives again after it was saved finds its result there already. It
            // would undo nobody's change, so it is not refused.
            return match content {
                Ok(content) if expense.matches(&content) => Ok(expense),
                _ => Err(DomainError::conflict(
                    "Someone else changed this expense. Reload it and try again.",
                )),
            };
        }
        let content = content?;
        keep_settled(&expense, group.as_ref(), "changed")?;
        let kept = Some(expense.category.as_str());
        authorize_category(&mut work, actor, &content.category, kept).await?;
        authorize_receipt(&mut work, actor, content.receipt, expense.receipt).await?;
        let group = authorize(&mut work, actor, expense.group, &content.shares).await?;
        expense.replace(content, actor, work.now);
        work.db.update_expense(&expense).await?;
        let kind = activity::Kind::ExpenseUpdated;
        record(
            &mut work,
            actor,
            kind,
            &expense,
            group.as_ref(),
            Data::new(),
        )
        .await?;
        tell(&mut work, actor, &expense, group.as_ref(), true).await?;
        work.commit().await?;
        Ok(expense)
    }

    pub async fn delete(&self, actor: Uuid, id: Uuid) -> DomainResult<()> {
        self.set_deleted(actor, id, true).await.map(|_| ())
    }

    pub async fn restore(&self, actor: Uuid, id: Uuid) -> DomainResult<Expense> {
        self.set_deleted(actor, id, false).await
    }

    async fn set_deleted(&self, actor: Uuid, id: Uuid, deleted: bool) -> DomainResult<Expense> {
        let mut work = self.runtime.begin().await?;
        let Seen { mut expense, group } = access::load_for_change(&mut work, actor, id).await?;
        if expense.deleted_at.is_some() == deleted {
            return Ok(expense);
        }
        let verb = if deleted { "deleted" } else { "restored" };
        keep_settled(&expense, group.as_ref(), verb)?;
        expense.deleted_at = deleted.then_some(work.now);
        expense.updated_by = actor;
        expense.updated_at = work.now;
        work.db.update_expense(&expense).await?;
        let kind = if deleted {
            activity::Kind::ExpenseDeleted
        } else {
            activity::Kind::ExpenseRestored
        };
        record(
            &mut work,
            actor,
            kind,
            &expense,
            group.as_ref(),
            Data::new(),
        )
        .await?;
        work.commit().await?;
        Ok(expense)
    }
}

/// Refuses to touch an expense of someone who left the group. Leaving takes a settled balance, so
/// a change could give them a debt in a group they can no longer act in.
fn keep_settled(expense: &Expense, group: Option<&Group>, verb: &str) -> DomainResult<()> {
    match group {
        Some(group) if !access::all_members(group, &expense.shares) => Err(DomainError::conflict(
            format!("Someone in this expense has left the group, so it cannot be {verb}."),
        )),
        _ => Ok(()),
    }
}

/// What `input` makes of `expense`. An edit keeps the currency and date it leaves out.
fn edited(expense: &Expense, mut input: ExpenseInput, work: &Work) -> DomainResult<Normalized> {
    input.group = expense.group;
    if input.currency.is_empty() {
        expense.currency.clone_into(&mut input.currency);
    }
    if input.date.is_empty() {
        input.date = expense.date.to_string();
    }
    match expense.kind {
        Kind::Payment => payment(repayment(input)?, work.today()),
        Kind::Expense => normalize(input, work.today()),
    }
}

/// Books an expense.
pub async fn create(
    work: &mut Work,
    actor: Uuid,
    mut input: ExpenseInput,
) -> DomainResult<Expense> {
    if let Some(saved) = existing(work, actor, input.id, Kind::Expense, input.group).await? {
        return Ok(saved);
    }
    default_currency(work, actor, input.group, &mut input.currency).await?;
    let (id, group) = (input.id, input.group);
    let content = normalize(input, work.today())?;
    authorize_category(work, actor, &content.category, None).await?;
    authorize_receipt(work, actor, content.receipt, None).await?;
    let booked = authorize(work, actor, group, &content.shares).await?;
    let expense = Expense::new(new_id(id), Kind::Expense, group, actor, content, work.now);
    if let Some(saved) = insert(work, actor, &expense).await? {
        return Ok(saved);
    }
    let kind = activity::Kind::ExpenseCreated;
    record(work, actor, kind, &expense, booked.as_ref(), Data::new()).await?;
    tell(work, actor, &expense, booked.as_ref(), false).await?;
    Ok(expense)
}

/// Books a settle-up payment.
pub async fn record_payment(
    work: &mut Work,
    actor: Uuid,
    mut input: PaymentInput,
) -> DomainResult<Expense> {
    if let Some(saved) = existing(work, actor, input.id, Kind::Payment, input.group).await? {
        return Ok(saved);
    }
    default_currency(work, actor, input.group, &mut input.currency).await?;
    let (id, group, from, to) = (input.id, input.group, input.from, input.to);
    let content = payment(input, work.today())?;
    if group.is_none() && actor != from && actor != to {
        return Err(DomainError::invalid(
            "fromUserId",
            "You must be part of a payment outside a group.",
        ));
    }
    let booked = authorize(work, actor, group, &content.shares).await?;
    let people = person::index(work, &[from, to]).await?;
    let (Some(payer), Some(recipient)) = (people.get(&from), people.get(&to)) else {
        return Err(DomainError::invalid("toUserId", "Unknown person."));
    };
    let expense = Expense::new(new_id(id), Kind::Payment, group, actor, content, work.now);
    if let Some(saved) = insert(work, actor, &expense).await? {
        return Ok(saved);
    }
    let names = Data::from_iter([
        ("fromName".to_owned(), payer.name.as_str().into()),
        ("toName".to_owned(), recipient.name.as_str().into()),
    ]);
    let kind = activity::Kind::PaymentCreated;
    record(work, actor, kind, &expense, booked.as_ref(), names).await?;
    if to != actor {
        let amount = money::format(expense.total, expense.currency);
        let notice = recipient.notice(
            person::Kind::PaymentReceived,
            format!("{} paid you {amount}", payer.name),
            vec![format!(
                "{} recorded a payment of {amount} to you.",
                payer.name
            )],
            work.link(&format!("/expenses/{}", expense.id)),
        );
        if let Some(notice) = notice {
            work.notify(notice);
        }
    }
    Ok(expense)
}

fn new_id(id: Option<Uuid>) -> Uuid {
    id.filter(|id| !id.is_nil()).unwrap_or_else(Uuid::new_v4)
}

/// The expense with an id the caller chose, when it exists, so sending one twice books it once.
/// An id that names another kind of expense, or one in another group, is taken.
async fn existing(
    work: &mut Work,
    actor: Uuid,
    id: Option<Uuid>,
    kind: Kind,
    group: Option<Uuid>,
) -> DomainResult<Option<Expense>> {
    let Some(id) = id else {
        return Ok(None);
    };
    if work.db.expense(id).await?.is_none() {
        return Ok(None);
    }
    match access::load(work, actor, id).await {
        Ok(Seen { expense, .. }) if expense.kind == kind && expense.group == group => {
            Ok(Some(expense))
        }
        Err(error) if !error.is_not_found() => Err(error),
        _ => Err(DomainError::taken()),
    }
}

/// Saves `expense`. When a request with the same id saved its expense first, returns that one.
async fn insert(work: &mut Work, actor: Uuid, expense: &Expense) -> DomainResult<Option<Expense>> {
    if work.db.insert_expense(expense).await? {
        return Ok(None);
    }
    existing(work, actor, Some(expense.id), expense.kind, expense.group)
        .await?
        .map(Some)
        .ok_or_else(DomainError::taken)
}

/// Fills in the currency a request leaves out: the group's, or the actor's own outside groups.
async fn default_currency(
    work: &mut Work,
    actor: Uuid,
    group: Option<Uuid>,
    currency: &mut String,
) -> DomainResult<()> {
    if !currency.is_empty() {
        return Ok(());
    }
    let code = match group {
        Some(id) => {
            work.db
                .group(id)
                .await?
                .filter(|group| group.has(actor))
                .ok_or_else(|| DomainError::invalid("groupId", "Group not found."))?
                .default_currency
        }
        None => person::find(work, actor).await?.default_currency,
    };
    code.clone_into(currency);
    Ok(())
}

/// Puts what happened to `expense` in the feed of its people and its group.
pub(crate) async fn record(
    work: &mut Work,
    actor: Uuid,
    kind: activity::Kind,
    expense: &Expense,
    group: Option<&Group>,
    mut extra: Data,
) -> DomainResult<()> {
    let mut event = Event::new(actor, kind)
        .involving(&expense.people())
        .with("description", expense.description.as_str())
        .with("amount", expense.total)
        .with("currency", expense.currency);
    event.expense = Some(expense.id);
    event.group = expense.group;
    if let Some(group) = group {
        event = event
            .involving(&group.members)
            .with("groupName", group.name.as_str());
    }
    event.data.append(&mut extra);
    activity::record(work, event).await
}

/// Tells everyone else in the expense about it, each with their own share.
async fn tell(
    work: &mut Work,
    actor: Uuid,
    expense: &Expense,
    group: Option<&Group>,
    updated: bool,
) -> DomainResult<()> {
    if work.quiet {
        return Ok(());
    }
    // The actor need not take part in an expense of a group.
    let mut ids = expense.people();
    ids.push(actor);
    let people = person::index(work, &ids).await?;
    let actor_name = person::named(&people, actor);
    let (verb, kind) = if updated {
        ("updated", person::Kind::ExpenseUpdated)
    } else {
        ("added", person::Kind::ExpenseAdded)
    };
    let within = group.map_or_else(String::new, |group| format!(" in {}", group.name));
    let description = &expense.description;
    let total = money::format(expense.total, expense.currency);
    let link = work.link(&format!("/expenses/{}", expense.id));
    for share in expense.shares.iter().filter(|share| share.person != actor) {
        let amount = money::format(share.net().abs(), expense.currency);
        let line = match share.net() {
            net if net < 0 => format!("Your share: {amount}."),
            0 => "You are settled on this one.".to_owned(),
            _ => format!("You get back {amount}."),
        };
        let notice = people.get(&share.person).and_then(|person| {
            person.notice(
                kind,
                format!("{actor_name} {verb} “{description}”{within}"),
                vec![
                    format!("{actor_name} {verb} “{description}” ({total}){within}."),
                    line,
                ],
                link.clone(),
            )
        });
        if let Some(notice) = notice {
            work.notify(notice);
        }
    }
    Ok(())
}
