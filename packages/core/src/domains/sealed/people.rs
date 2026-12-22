//! Who is in an encrypted group. Its key decides who can read it, and a manager's device hands the
//! key out. The server keeps who said yes, so nobody finds themselves in a group they never heard
//! of, and carries requests to join to the managers.

use jiff::Timestamp;
use uuid::Uuid;

use crate::domains::invite::{Invite, TTL};
use crate::domains::person::Person;
use crate::domains::sealed::model::{Invitation, Issued, MAX_PEOPLE, MAX_SPACES, Member, Space};
use crate::domains::sealed::service::{SealedService, group};
use crate::shared::errors::{DomainError, DomainResult};

const MAX_TOKEN: usize = 128;

impl SealedService {
    /// Everyone who said yes to a group, with when they did. Those without its key are waiting for
    /// a manager.
    pub async fn people(
        &self,
        account: Uuid,
        space: Uuid,
    ) -> DomainResult<Vec<(Person, Uuid, Timestamp)>> {
        self.place(account, space).await?;
        let mut work = self.runtime.begin().await?;
        let members = work.db.members(space).await?;
        let accounts: Vec<Uuid> = members.iter().map(|member| member.account).collect();
        let people = work.db.people_by_account(&accounts).await?;
        Ok(people
            .into_iter()
            .filter_map(|person| {
                let account = person.account_id?;
                let member = members.iter().find(|member| member.account == account)?;
                Some((person, account, member.joined_at))
            })
            .collect())
    }

    /// A new link to a group. It replaces the one the same person made before.
    pub async fn invite(&self, account: Uuid, space: Uuid) -> DomainResult<Issued> {
        if space == account || !self.place(account, space).await?.is_manager {
            return Err(DomainError::forbidden(
                "Only someone who manages this group can invite people.",
            ));
        }
        let mut work = self.runtime.begin().await?;
        group(&mut work, space).await?;
        let (invite, token) = Invite::new(space, account, work.now)?;
        let expires_at = work.now + TTL;
        work.db
            .insert_invitation(&Invitation {
                space,
                created_by: account,
                token_hash: invite.token_hash,
                expires_at,
                created_at: work.now,
            })
            .await?;
        work.commit().await?;
        Ok(Issued { token, expires_at })
    }

    /// Ends every link to a group.
    pub async fn uninvite(&self, account: Uuid, space: Uuid) -> DomainResult<()> {
        if !self.place(account, space).await?.is_manager {
            return Err(DomainError::forbidden(
                "Only someone who manages this group can do this.",
            ));
        }
        let mut work = self.runtime.begin().await?;
        work.db.delete_invitations(space).await?;
        work.commit().await
    }

    /// Asks to join the group a link leads to. Answers the group and the account that made the
    /// link, whose key the device checks.
    pub async fn ask(&self, account: Uuid, token: &str) -> DomainResult<(Space, Uuid, Person)> {
        let missing = || DomainError::not_found("Invite");
        if self.vaults.own(account).await?.is_none() {
            return Err(DomainError::business_rule(
                "This group is encrypted. Turn on encryption for your account to join it.",
                "ENCRYPTION_REQUIRED",
            ));
        }
        if token.is_empty() || token.len() > MAX_TOKEN {
            return Err(missing());
        }
        let hash = Invite::hash(token);
        let mut work = self.runtime.begin().await?;
        let now = work.now;
        let link = work.db.invitation(&hash).await?.ok_or_else(missing)?;
        let space = group(&mut work, link.space).await.map_err(|_| missing())?;
        // Read again with the group locked, so a link revoked a moment ago lets nobody in.
        let link = work
            .db
            .invitation(&hash)
            .await?
            .filter(|link| now < link.expires_at)
            .ok_or_else(missing)?;
        let inviter = self.vaults.shared(space.id, link.created_by).await?;
        if !inviter.is_some_and(|place| place.is_manager) {
            return Err(missing());
        }
        let found = work.db.person_by_account(link.created_by).await?;
        let person = found.ok_or_else(missing)?;
        let members = work.db.members(space.id).await?;
        if members.iter().all(|member| member.account != account) {
            if members.len() >= MAX_PEOPLE {
                return Err(DomainError::conflict(format!(
                    "This group already has {MAX_PEOPLE} members, the most a group can have."
                )));
            }
            if work.db.spaces(account).await?.len() >= MAX_SPACES {
                return Err(DomainError::conflict(format!(
                    "You are already in {MAX_SPACES} groups, the most one person can be in. Leave or delete a group you no longer use first."
                )));
            }
            work.db
                .insert_member(Member {
                    space: space.id,
                    account,
                    joined_at: now,
                })
                .await?;
            work.commit().await?;
        }
        Ok((space, link.created_by, person))
    }

    /// Takes someone off a group's list: themselves, or anyone when a manager asks. Their device or
    /// the manager's takes the key away first. The last one to go takes the group with them.
    pub async fn remove(&self, account: Uuid, space: Uuid, target: Uuid) -> DomainResult<()> {
        let missing = || DomainError::not_found("Member");
        if target != account && !self.place(account, space).await?.is_manager {
            return Err(DomainError::forbidden(
                "Only someone who manages this group can remove people.",
            ));
        }
        if self.vaults.shared(space, target).await?.is_some() {
            return Err(DomainError::conflict(
                "This person still has the group's key. Sync, then try again.",
            ));
        }
        let mut work = self.runtime.begin().await?;
        group(&mut work, space).await.map_err(|_| missing())?;
        if !work.db.delete_member(space, target).await? {
            return Err(missing());
        }
        let is_empty = work.db.members(space).await?.is_empty();
        work.commit().await?;
        if is_empty {
            self.erase(space).await?;
        }
        Ok(())
    }
}
