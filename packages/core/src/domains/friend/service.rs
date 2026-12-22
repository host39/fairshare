use uuid::Uuid;

use crate::domains::activity::{self, Event};
use crate::domains::balance;
use crate::domains::person::{self, Person};
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::money::Balances;
use crate::shared::types::{PaginatedResult, PaginationOptions};

/// Someone and what they owe the caller.
#[derive(Clone, Debug)]
pub struct Friend {
    pub person: Person,
    pub balances: Balances,
}

/// The part of a balance that belongs to one group.
#[derive(Clone, Debug)]
pub struct GroupShare {
    pub group: Uuid,
    pub name: String,
    pub balances: Balances,
}

#[derive(Clone, Debug)]
pub struct FriendDetail {
    pub friend: Friend,
    /// The groups with an open balance, by name.
    pub groups: Vec<GroupShare>,
    pub direct: Balances,
}

#[derive(Clone)]
pub struct FriendService {
    runtime: Runtime,
}

impl FriendService {
    pub fn new(runtime: Runtime) -> Self {
        Self { runtime }
    }

    /// Everyone `me` is connected to or has an open balance with, by name.
    pub async fn list(
        &self,
        me: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Friend>> {
        let mut work = self.runtime.begin().await?;
        let mut ids = work.db.connections(me).await?;
        let mut sheet = balance::sheet(&mut work, me).await?;
        ids.extend(
            sheet
                .friends
                .iter()
                .filter(|(_, balances)| !balances.total.is_settled())
                .map(|(id, _)| *id),
        );
        ids.retain(|id| *id != me);
        let people = PaginatedResult::slice(work.db.people(&ids).await?, page);
        let friends = people.items.into_iter().map(|person| Friend {
            balances: sheet.friends.remove(&person.id).unwrap_or_default().total,
            person,
        });
        Ok(PaginatedResult {
            items: friends.collect(),
            total: people.total,
        })
    }

    pub async fn add(&self, me: Uuid, email: &str, name: &str) -> DomainResult<Friend> {
        let mut work = self.runtime.begin().await?;
        let actor = person::find(&mut work, me).await?;
        let (friend, is_new) = person::ensure(&mut work, email, name, &actor).await?;
        if friend.id == me {
            return Err(DomainError::invalid(
                "email",
                "You cannot add yourself as a friend.",
            ));
        }
        work.db.add_friend(me, friend.id).await?;
        let event = Event::new(me, activity::Kind::FriendAdded)
            .involving(&[friend.id])
            .with("targetName", friend.name.as_str())
            .with("targetId", friend.id.to_string());
        activity::record(&mut work, event).await?;
        if is_new {
            person::send_invite(&mut work, &friend, &actor);
        }
        let detail = detail(&mut work, me, friend.id).await?;
        work.commit().await?;
        Ok(detail.friend)
    }

    pub async fn get(&self, me: Uuid, id: Uuid) -> DomainResult<FriendDetail> {
        detail(&mut self.runtime.begin().await?, me, id).await
    }

    /// Gives a friend known only by name an email address.
    pub async fn invite(&self, me: Uuid, id: Uuid, email: &str) -> DomainResult<FriendDetail> {
        let mut work = self.runtime.begin().await?;
        person::attach_email(&mut work, me, id, email).await?;
        let detail = detail(&mut work, me, id).await?;
        work.commit().await?;
        Ok(detail)
    }

    pub async fn remove(&self, me: Uuid, id: Uuid) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        work.db.lock_connection(me, id).await?;
        let friend = detail(&mut work, me, id).await?.friend;
        if !friend.balances.is_settled() {
            return Err(DomainError::conflict(format!(
                "Settle up with {} before removing them.",
                friend.person.name
            )));
        }
        if !work.db.remove_friend(me, id).await? {
            return Err(DomainError::conflict(format!(
                "You share a group with {}. Leave the group to stop being connected.",
                friend.person.name
            )));
        }
        work.commit().await
    }
}

/// Someone `me` is connected to or has an open balance with.
async fn detail(work: &mut Work, me: Uuid, id: Uuid) -> DomainResult<FriendDetail> {
    let connected = id != me && work.db.connected(me, id).await?;
    let mut sheet = balance::sheet(work, me).await?;
    let balances = sheet.friends.remove(&id).unwrap_or_default();
    if !connected && balances.total.is_settled() {
        return Err(DomainError::not_found("Friend"));
    }
    let mut groups: Vec<GroupShare> = balances
        .groups
        .into_iter()
        .filter(|(_, balances)| !balances.is_settled())
        .map(|(group, balances)| GroupShare {
            group,
            name: sheet.names.remove(&group).unwrap_or_default(),
            balances,
        })
        .collect();
    groups.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(FriendDetail {
        friend: Friend {
            person: person::find(work, id).await?,
            balances: balances.total,
        },
        groups,
        direct: balances.direct,
    })
}
