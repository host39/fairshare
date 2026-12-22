use std::sync::Arc;

use uuid::Uuid;

use crate::domains::group::{self, Group, GroupView};
use crate::domains::invite::model::{Invite, MAX_ACTIVE};
use crate::domains::person;
use crate::ports::accounts::Accounts;
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};
use crate::shared::types::{PaginatedResult, PaginationOptions};

const MAX_TOKEN: usize = 128;

/// A new link, whose address is shown once.
#[derive(Clone, Debug)]
pub struct IssuedInvite {
    pub invite: Invite,
    pub token: String,
    pub url: String,
}

/// What someone sees before they join.
#[derive(Clone, Debug)]
pub struct Preview {
    pub group: Group,
    pub inviter: String,
}

#[derive(Clone)]
pub struct InviteService {
    runtime: Runtime,
    accounts: Arc<dyn Accounts>,
}

impl InviteService {
    pub fn new(runtime: Runtime, accounts: Arc<dyn Accounts>) -> Self {
        Self { runtime, accounts }
    }

    pub async fn create(&self, actor: Uuid, group: Uuid) -> DomainResult<IssuedInvite> {
        let mut work = self.runtime.begin().await?;
        // Locked, so links made at the same time cannot pass the limit together.
        let group = work
            .db
            .lock_group(group)
            .await?
            .filter(|group| group.has(actor))
            .ok_or_else(|| DomainError::not_found("Group"))?;
        if group.archived_at.is_some() {
            return Err(DomainError::conflict(
                "Unarchive the group before inviting people.",
            ));
        }
        if usable(&mut work, &group).await?.len() >= MAX_ACTIVE {
            return Err(DomainError::conflict(format!(
                "This group already has {MAX_ACTIVE} invite links, the most it can have. Revoke one you no longer need first."
            )));
        }
        let (invite, token) = Invite::new(group.id, actor, work.now)?;
        work.db.insert_invite(&invite).await?;
        let url = work.link(&format!("/join/{token}"));
        work.commit().await?;
        Ok(IssuedInvite { invite, token, url })
    }

    pub async fn list(
        &self,
        actor: Uuid,
        group: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Invite>> {
        let mut work = self.runtime.begin().await?;
        let group = group::member(&mut work, actor, group).await?;
        let invites = usable(&mut work, &group).await?;
        Ok(PaginatedResult::slice(invites, page))
    }

    pub async fn revoke(&self, actor: Uuid, group: Uuid, id: Uuid) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        group::member(&mut work, actor, group).await?;
        if !work.db.delete_invite(group, id).await? {
            return Err(DomainError::not_found("Invite"));
        }
        work.commit().await
    }

    pub async fn preview(&self, token: &str) -> DomainResult<Preview> {
        let mut work = self.runtime.begin().await?;
        let (invite, group) = find(&mut work, self.accounts.as_ref(), token).await?;
        let inviter = person::find(&mut work, invite.created_by).await?;
        Ok(Preview {
            group,
            inviter: inviter.name,
        })
    }

    pub async fn accept(&self, actor: Uuid, token: &str) -> DomainResult<GroupView> {
        let mut work = self.runtime.begin().await?;
        let accounts = self.accounts.as_ref();
        let (invite, _) = find(&mut work, accounts, token).await?;
        // Checked again with the group locked, so a creator removed a moment ago cannot still let
        // someone in.
        work.db.lock_group(invite.group).await?;
        find(&mut work, accounts, token).await?;
        let group = group::join(&mut work, actor, invite.group).await?;
        let view = group::view(&mut work, actor, group).await?;
        work.commit().await?;
        Ok(view)
    }
}

/// The links of `group` that still work. A link ends when its creator leaves.
async fn usable(work: &mut Work, group: &Group) -> DomainResult<Vec<Invite>> {
    let mut invites = work.db.invites(group.id, work.now).await?;
    invites.retain(|invite| group.has(invite.created_by));
    Ok(invites)
}

/// Whether `token` belongs to a link that works now.
pub async fn is_live(work: &mut Work, accounts: &dyn Accounts, token: &str) -> DomainResult<bool> {
    match find(work, accounts, token).await {
        Ok(_) => Ok(true),
        Err(error) if error.is_not_found() => Ok(false),
        Err(error) => Err(error),
    }
}

/// The link of `token` and its group. An unknown, expired or revoked link, one to an archived
/// group, and one whose creator left or was disabled are all just not found.
async fn find(
    work: &mut Work,
    accounts: &dyn Accounts,
    token: &str,
) -> DomainResult<(Invite, Group)> {
    let missing = || DomainError::not_found("Invite");
    if token.is_empty() || token.len() > MAX_TOKEN {
        return Err(missing());
    }
    let now = work.now;
    let invite = work
        .db
        .invite_by_hash(&Invite::hash(token))
        .await?
        .filter(|invite| now < invite.expires_at)
        .ok_or_else(missing)?;
    let group = work
        .db
        .group(invite.group)
        .await?
        .filter(|group| group.archived_at.is_none() && group.has(invite.created_by))
        .ok_or_else(missing)?;
    let creator = person::find(work, invite.created_by).await?;
    let account = creator.account_id.ok_or_else(missing)?;
    if !accounts.active(&[account]).await?.contains(&account) {
        return Err(missing());
    }
    Ok((invite, group))
}
