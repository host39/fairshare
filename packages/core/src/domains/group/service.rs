use std::collections::{BTreeMap, BTreeSet};

use jiff::SignedDuration;
use uuid::Uuid;

use crate::domains::activity::{self, Event};
use crate::domains::balance::{self, Debt};
use crate::domains::group::model::{Group, GroupPatch, MAX_JOINED, MAX_MEMBERS};
use crate::domains::person::{self, Person, Status};
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::Balances;
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// One person is emailed at most this often a day about the same person adding them to groups.
/// Later additions reach only their devices.
const MAX_ADDED_EMAILS: u32 = 3;
const ADDED_WINDOW: SignedDuration = SignedDuration::from_hours(24);

/// A group with its members and the caller's balance in it.
#[derive(Clone, Debug)]
pub struct GroupView {
    pub group: Group,
    pub people: Vec<Person>,
    pub balances: Balances,
}

/// Someone to add. Without an email they are known only by name.
#[derive(Clone, Debug, Default)]
pub struct Invitee {
    pub email: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct NewGroup {
    /// Chosen by a device that was offline, so sending it twice makes one group.
    pub id: Option<Uuid>,
    pub patch: GroupPatch,
    pub members: Vec<Invitee>,
    /// People the caller is connected to already, as in an import.
    pub people: Vec<Uuid>,
}

/// Everyone's balance in a group and how to settle up.
#[derive(Clone, Debug)]
pub struct GroupSheet {
    pub members: BTreeMap<Uuid, Balances>,
    pub debts: Vec<Debt>,
}

#[derive(Clone)]
pub struct GroupService {
    runtime: Runtime,
}

impl GroupService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    pub async fn create(&self, actor: Uuid, input: NewGroup) -> DomainResult<GroupView> {
        let mut work = self.runtime.begin().await?;
        let group = create(&mut work, actor, input).await?;
        let view = view(&mut work, actor, group).await?;
        work.commit().await?;
        Ok(view)
    }

    pub async fn get(&self, actor: Uuid, id: Uuid) -> DomainResult<GroupView> {
        let mut work = self.runtime.begin().await?;
        let group = member(&mut work, actor, id).await?;
        view(&mut work, actor, group).await
    }

    /// The groups `actor` belongs to, the latest changed first.
    pub async fn list(
        &self,
        actor: Uuid,
        archived: bool,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<GroupView>> {
        let mut work = self.runtime.begin().await?;
        let groups = work.db.groups_of(actor, archived).await?;
        let page = PaginatedResult::slice(groups, page);
        let mut sheet = balance::sheet(&mut work, actor).await?;
        let ids: Vec<Uuid> = page
            .items
            .iter()
            .flat_map(|group| group.members.iter().copied())
            .collect();
        let people = person::index(&mut work, &ids).await?;
        let views = page.items.into_iter().map(|group| GroupView {
            people: group
                .members
                .iter()
                .filter_map(|id| people.get(id).cloned())
                .collect(),
            balances: sheet.groups.remove(&group.id).unwrap_or_default(),
            group,
        });
        Ok(PaginatedResult {
            items: views.collect(),
            total: page.total,
        })
    }

    pub async fn update(
        &self,
        actor: Uuid,
        id: Uuid,
        patch: GroupPatch,
    ) -> DomainResult<GroupView> {
        let mut work = self.runtime.begin().await?;
        let mut group = locked(&mut work, actor, id).await?;
        group.apply(patch, work.now)?;
        work.db.update_group(&group).await?;
        record(&mut work, actor, activity::Kind::GroupUpdated, &group, None).await?;
        let view = view(&mut work, actor, group).await?;
        work.commit().await?;
        Ok(view)
    }

    /// Removes a settled group with its expenses and history. Only whoever created it may, or any
    /// member once they left, because anyone with an invite link can become a member.
    pub async fn delete(&self, actor: Uuid, id: Uuid) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        let group = locked(&mut work, actor, id).await?;
        if actor != group.created_by && group.has(group.created_by) {
            return Err(DomainError::forbidden(
                "Only the person who created this group can delete it.",
            ));
        }
        if !balance::is_settled(&mut work, id, None).await? {
            return Err(DomainError::conflict(
                "Settle all balances before deleting the group.",
            ));
        }
        // Without the group's id, so the entry outlives the group.
        let event = Event::new(actor, activity::Kind::GroupDeleted)
            .involving(&group.members)
            .with("groupName", group.name.as_str());
        activity::record(&mut work, event).await?;
        work.db.delete_group(id).await?;
        work.commit().await
    }

    pub async fn add_member(
        &self,
        actor: Uuid,
        id: Uuid,
        invitee: Invitee,
    ) -> DomainResult<GroupView> {
        let mut work = self.runtime.begin().await?;
        let mut group = locked(&mut work, actor, id).await?;
        if group.members.len() >= MAX_MEMBERS {
            return Err(full());
        }
        let me = person::find(&mut work, actor).await?;
        let (added, is_new) = person::ensure(&mut work, &invitee.email, &invitee.name, &me).await?;
        if group.has(added.id) {
            return Err(DomainError::conflict(format!(
                "{} is already in this group.",
                added.name
            )));
        }
        enroll(&mut work, actor, &mut group, &added).await?;
        let kind = activity::Kind::GroupMemberAdded;
        record(&mut work, actor, kind, &group, Some(&added)).await?;
        if is_new {
            person::send_invite(&mut work, &added, &me);
        }
        tell_added(&mut work, &me, &group, &added).await?;
        let view = view(&mut work, actor, group).await?;
        work.commit().await?;
        Ok(view)
    }

    /// Removes a settled member. Members may remove themselves.
    pub async fn remove_member(&self, actor: Uuid, id: Uuid, target: Uuid) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        // Locked, so two members leaving at once cannot both pass the checks, and an expense
        // booked meanwhile either counts in the balance or is refused.
        let group = locked(&mut work, actor, id).await?;
        if !group.has(target) {
            return Err(DomainError::not_found("Member"));
        }
        if !balance::is_settled(&mut work, id, Some(target)).await? {
            return Err(DomainError::conflict(
                "That person still has an outstanding balance in this group.",
            ));
        }
        let people = work.db.people(&group.members).await?;
        let (leaving, staying): (Vec<_>, Vec<_>) =
            people.into_iter().partition(|person| person.id == target);
        // Nobody could open or delete a group in which nobody can sign in.
        if staying
            .iter()
            .all(|person| person.status() == Status::Placeholder)
        {
            return Err(DomainError::conflict(
                "You are the last member who can open this group. Delete the group instead, or add someone first.",
            ));
        }
        work.db.remove_member(id, target, work.now).await?;
        let kind = activity::Kind::GroupMemberRemoved;
        record(&mut work, actor, kind, &group, leaving.first()).await?;
        work.commit().await
    }

    pub async fn balances(&self, actor: Uuid, id: Uuid) -> DomainResult<GroupSheet> {
        let mut work = self.runtime.begin().await?;
        let group = member(&mut work, actor, id).await?;
        let balances = balance::group_balances(&mut work, id, group.simplify_debts).await?;
        let mut members = balances.members;
        // Someone who left shows only while they are not settled.
        members.retain(|person, balances| group.has(*person) || !balances.is_settled());
        for person in &group.members {
            members.entry(*person).or_default();
        }
        Ok(GroupSheet {
            members,
            debts: balances.debts,
        })
    }
}

/// The group, if `actor` belongs to it.
pub async fn member(work: &mut Work, actor: Uuid, id: Uuid) -> DomainResult<Group> {
    only_member(actor, work.db.group(id).await?)
}

/// [`member`], with the group locked for a change.
async fn locked(work: &mut Work, actor: Uuid, id: Uuid) -> DomainResult<Group> {
    only_member(actor, work.db.lock_group(id).await?)
}

fn only_member(actor: Uuid, group: Option<Group>) -> DomainResult<Group> {
    group
        .filter(|group| group.has(actor))
        .ok_or_else(|| DomainError::not_found("Group"))
}

/// The group with an id the caller chose, when it exists already and they belong to it.
pub async fn existing(
    work: &mut Work,
    actor: Uuid,
    id: Option<Uuid>,
) -> DomainResult<Option<Group>> {
    let Some(id) = id else {
        return Ok(None);
    };
    match work.db.group(id).await? {
        Some(group) if !group.has(actor) => Err(DomainError::taken()),
        found => Ok(found),
    }
}

/// Makes a group of `actor` and the people they add.
pub async fn create(work: &mut Work, actor: Uuid, mut input: NewGroup) -> DomainResult<Group> {
    if let Some(group) = existing(work, actor, input.id).await? {
        return Ok(group);
    }
    if 1 + input.members.len() + input.people.len() > MAX_MEMBERS {
        return Err(full());
    }
    let me = person::find(work, actor).await?;
    let id = input
        .id
        .filter(|id| !id.is_nil())
        .unwrap_or_else(Uuid::new_v4);
    let mut group = Group::new(id, actor, me.default_currency, work.now);
    // Checked against the members, once they are known.
    let split = input.patch.default_split.take();
    input.patch.name.get_or_insert_default();
    group.apply(input.patch, work.now)?;
    if !work.db.insert_group(&group).await? {
        // A request with the same id saved its group first.
        let saved = existing(work, actor, Some(id)).await?;
        return saved.ok_or_else(DomainError::taken);
    }
    let mut people = vec![me.clone()];
    for invitee in &input.members {
        let (person, is_new) = person::ensure(work, &invitee.email, &invitee.name, &me).await?;
        if is_new {
            person::send_invite(work, &person, &me);
        }
        if people.iter().all(|known| known.id != person.id) {
            tell_added(work, &me, &group, &person).await?;
            people.push(person);
        }
    }
    for person in work.db.people(&input.people).await? {
        if people.iter().all(|known| known.id != person.id) {
            people.push(person);
        }
    }
    // In order of id, so requests adding some of the same people wait for each other instead of
    // deadlocking.
    people.sort_by_key(|person| person.id);
    for person in &people {
        enroll(work, actor, &mut group, person).await?;
    }
    if split.is_some() {
        let patch = GroupPatch {
            default_split: split,
            ..GroupPatch::default()
        };
        group.apply(patch, work.now)?;
        work.db.update_group(&group).await?;
    }
    record(work, actor, activity::Kind::GroupCreated, &group, None).await?;
    Ok(group)
}

/// Holds the group counts of `people` for the rest of the transaction, in order of id. Work that
/// adds the same people to several groups does this first, so two of them cannot deadlock.
pub(crate) async fn reserve(
    work: &mut Work,
    people: impl IntoIterator<Item = Uuid>,
) -> DomainResult<()> {
    for person in people.into_iter().collect::<BTreeSet<_>>() {
        work.db.joined_groups(person).await?;
    }
    Ok(())
}

/// Adds `actor` to a group they hold a link to. Joining twice changes nothing.
pub async fn join(work: &mut Work, actor: Uuid, id: Uuid) -> DomainResult<Group> {
    let mut group = work
        .db
        .lock_group(id)
        .await?
        .ok_or_else(|| DomainError::not_found("Group"))?;
    if group.has(actor) {
        return Ok(group);
    }
    if group.archived_at.is_some() {
        return Err(DomainError::conflict(format!(
            "{} is archived, so nobody new can join it.",
            group.name
        )));
    }
    if group.members.len() >= MAX_MEMBERS {
        return Err(DomainError::conflict(format!(
            "This group already has {MAX_MEMBERS} members, the most a group can have."
        )));
    }
    let me = person::find(work, actor).await?;
    enroll(work, actor, &mut group, &me).await?;
    let kind = activity::Kind::GroupMemberJoined;
    record(work, actor, kind, &group, Some(&me)).await?;
    Ok(group)
}

/// Adds `person` to `group`, unless they are in as many groups as one person may be.
async fn enroll(
    work: &mut Work,
    actor: Uuid,
    group: &mut Group,
    person: &Person,
) -> DomainResult<()> {
    if work.db.joined_groups(person.id).await? >= MAX_JOINED {
        return Err(DomainError::conflict(if person.id == actor {
            format!(
                "You are already in {MAX_JOINED} groups, the most one person can be in. Leave or delete a group you no longer use first."
            )
        } else {
            format!(
                "{} is already in {MAX_JOINED} groups, the most one person can be in.",
                person.name
            )
        }));
    }
    work.db.add_member(group.id, person.id, work.now).await?;
    group.members.push(person.id);
    Ok(())
}

fn full() -> DomainError {
    DomainError::invalid(
        "members",
        format!("A group can have at most {MAX_MEMBERS} members."),
    )
}

async fn tell_added(
    work: &mut Work,
    by: &Person,
    group: &Group,
    added: &Person,
) -> DomainResult<()> {
    let notice = added.notice(
        person::Kind::AddedToGroup,
        format!("{} added you to {}", by.name, group.name),
        vec![format!(
            "{} added you to the group “{}”.",
            by.name, group.name
        )],
        work.link(&format!("/groups/{}", group.id)),
    );
    let Some(mut notice) = notice.filter(|_| !work.quiet) else {
        return Ok(());
    };
    if notice.email.is_some() {
        let key = format!("added:{}:{}", by.id, added.id);
        let now = work.now;
        if !work
            .db
            .take(&key, MAX_ADDED_EMAILS, ADDED_WINDOW, now)
            .await?
        {
            notice.email = None;
        }
    }
    work.notify(notice);
    Ok(())
}

async fn record(
    work: &mut Work,
    actor: Uuid,
    kind: activity::Kind,
    group: &Group,
    target: Option<&Person>,
) -> DomainResult<()> {
    let mut event = Event::new(actor, kind)
        .group(group.id)
        .involving(&group.members)
        .with("groupName", group.name.as_str());
    if let Some(target) = target {
        event = event
            .with("targetName", target.name.as_str())
            .with("targetId", target.id.to_string());
    }
    activity::record(work, event).await
}

pub async fn view(work: &mut Work, actor: Uuid, group: Group) -> DomainResult<GroupView> {
    let people = work.db.people(&group.members).await?;
    let mut balances = balance::group_balances(work, group.id, group.simplify_debts).await?;
    Ok(GroupView {
        people,
        balances: balances.members.remove(&actor).unwrap_or_default(),
        group,
    })
}
