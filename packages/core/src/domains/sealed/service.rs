use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use uuid::Uuid;

use crate::domains::sealed::model::{
    Batch, MAX_BATCH, MAX_SEALED, MAX_SPACES, Member, PAGE_SIZE, Page, Record, Saved, Space, Write,
};
use crate::ports::blobs::BlobStore;
use crate::ports::store::{Runtime, Work};
use crate::ports::vaults::{Place, Vaults};
use crate::shared::errors::{DomainError, DomainResult};

const CLEANUP_BATCH: u32 = 100;

/// Encrypted records. Everyone here is an account, because that is whom the keys belong to.
#[derive(Clone)]
pub struct SealedService {
    pub(super) runtime: Runtime,
    pub(super) vaults: Arc<dyn Vaults>,
    pub(super) blobs: Arc<dyn BlobStore>,
}

impl SealedService {
    pub fn new(runtime: Runtime, vaults: Arc<dyn Vaults>, blobs: Arc<dyn BlobStore>) -> Self {
        Self {
            runtime,
            vaults,
            blobs,
        }
    }

    /// The account's own space, which starts empty, and the groups it said yes to, also those it
    /// has no key for yet.
    pub async fn spaces(&self, account: Uuid) -> DomainResult<Vec<Space>> {
        self.vaults.own(account).await?.ok_or_else(off)?;
        let mut work = self.runtime.begin().await?;
        let own = Space::new(account, Some(account), work.now);
        work.db.insert_space(&own).await?;
        let spaces = work.db.spaces(account).await?;
        work.commit().await?;
        Ok(spaces)
    }

    /// Opens a space for a group whose key the account just made.
    pub async fn create(&self, account: Uuid, id: Uuid) -> DomainResult<Space> {
        let place = self.vaults.shared(id, account).await?;
        if !place.is_some_and(|place| place.is_manager) {
            return Err(missing());
        }
        let mut work = self.runtime.begin().await?;
        // An account's own space has its id, so no group may take it first.
        if work.db.person_by_account(id).await?.is_some() {
            return Err(DomainError::taken());
        }
        let space = Space::new(id, None, work.now);
        if !work.db.insert_space(&space).await? {
            // Sent twice, or another member's group.
            let known = work.db.members(id).await?;
            if !known.iter().any(|member| member.account == account) {
                return Err(DomainError::taken());
            }
            return work.db.space(id).await?.ok_or_else(missing);
        }
        if work.db.spaces(account).await?.len() > MAX_SPACES {
            return Err(DomainError::conflict(format!(
                "You are already in {MAX_SPACES} groups, the most one person can be in. Leave or delete a group you no longer use first."
            )));
        }
        let joined_at = work.now;
        work.db
            .insert_member(Member {
                space: id,
                account,
                joined_at,
            })
            .await?;
        work.commit().await?;
        Ok(space)
    }

    /// Deletes a group with everything in it, and its key.
    pub async fn delete(&self, account: Uuid, id: Uuid) -> DomainResult<()> {
        if !self.place(account, id).await?.is_manager || id == account {
            return Err(DomainError::forbidden(
                "Only someone who manages this group can delete it.",
            ));
        }
        self.erase(id).await
    }

    pub async fn read(
        &self,
        account: Uuid,
        space: Uuid,
        after: i64,
        limit: usize,
    ) -> DomainResult<Page> {
        self.place(account, space).await?;
        let mut work = self.runtime.begin().await?;
        let limit = limit.clamp(1, MAX_BATCH);
        let mut records = work.db.records_after(space, after, limit + 1).await?;
        let mut size = 0;
        let fits = records
            .iter()
            .take(limit)
            .take_while(|record| {
                size += record.sealed.as_ref().map_or(0, String::len);
                size <= PAGE_SIZE
            })
            .count()
            .max(1);
        let has_more = records.len() > fits;
        records.truncate(fits);
        Ok(Page { records, has_more })
    }

    /// Saves changes to records. One made to a version that is no longer the latest is not saved,
    /// and the answer has the record as it is now.
    pub async fn write(
        &self,
        account: Uuid,
        space: Uuid,
        writes: Vec<Write>,
    ) -> DomainResult<Batch> {
        let place = self.place(account, space).await?;
        check(&place, &writes)?;
        let mut work = self.runtime.begin().await?;
        let mut target = work.db.lock_space(space).await?.ok_or_else(missing)?;
        let ids: Vec<Uuid> = writes.iter().map(|write| write.id).collect();
        let mut known: HashMap<Uuid, Record> = work
            .db
            .records(space, &ids)
            .await?
            .into_iter()
            .map(|record| (record.id, record))
            .collect();
        let mut batch = Batch::default();
        let mut records = Vec::with_capacity(writes.len());
        for write in writes {
            let before = known.remove(&write.id);
            let version = before.as_ref().map_or(0, |record| record.version);
            if let Some(before) = before {
                if write.base != version {
                    batch.conflicts.push(before);
                    continue;
                }
                target.size -= before.size();
            } else {
                target.records += 1;
            }
            target.revision += 1;
            let record = Record {
                id: write.id,
                space,
                version: version + 1,
                revision: target.revision,
                author: Some(account),
                kid: write.kid,
                sealed: write.sealed,
                updated_at: work.now,
            };
            target.size += record.size();
            batch.saved.push(Saved {
                id: record.id,
                version: record.version,
            });
            records.push(record);
        }
        if target.is_full() {
            return Err(full());
        }
        work.db.save_records(&records).await?;
        work.db.update_space(&target).await?;
        work.commit().await?;
        Ok(batch)
    }

    /// Removes what belongs to spaces that are gone.
    pub async fn clean_up(&self) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        let now = work.now;
        work.db.purge_invitations(now).await?;
        let abandoned = work.db.abandoned_spaces(CLEANUP_BATCH).await?;
        work.commit().await?;
        for space in abandoned {
            self.erase(space).await?;
        }
        self.sweep().await
    }

    /// The spaces of `account`, or an error while someone else is in one.
    pub(crate) async fn alone(&self, account: Uuid) -> DomainResult<Vec<Uuid>> {
        let mut work = self.runtime.begin().await?;
        let mut spaces = Vec::new();
        for space in work.db.spaces(account).await? {
            for member in work.db.members(space.id).await? {
                let other = member.account != account;
                if other
                    && self
                        .vaults
                        .shared(space.id, member.account)
                        .await?
                        .is_some()
                {
                    return Err(DomainError::business_rule(
                        "You share an encrypted group. Leave it, or remove the others from it first.",
                        "ENCRYPTION_SHARED",
                    ));
                }
            }
            spaces.push(space.id);
        }
        Ok(spaces)
    }

    pub(crate) async fn erase(&self, space: Uuid) -> DomainResult<()> {
        let mut work = self.runtime.begin().await?;
        work.db.delete_space(space).await?;
        work.commit().await?;
        self.vaults.forget(space).await
    }

    /// The account's place in `space`. Any other space is not found.
    pub(super) async fn place(&self, account: Uuid, space: Uuid) -> DomainResult<Place> {
        if space == account {
            return self.vaults.own(account).await?.ok_or_else(off);
        }
        self.vaults
            .shared(space, account)
            .await?
            .ok_or_else(missing)
    }
}

fn check(place: &Place, writes: &[Write]) -> DomainResult<()> {
    if writes.is_empty() || writes.len() > MAX_BATCH {
        return Err(DomainError::invalid(
            "records",
            format!("Send 1 to {MAX_BATCH} records at a time."),
        ));
    }
    let mut seen = HashSet::new();
    for (index, write) in writes.iter().enumerate() {
        let path = |field: &str| format!("records[{index}].{field}");
        if !seen.insert(write.id) {
            return Err(DomainError::invalid(
                path("id"),
                "Send each record once at a time.",
            ));
        }
        let Some(sealed) = &write.sealed else {
            continue;
        };
        if sealed.is_empty() || sealed.len() > MAX_SEALED {
            return Err(DomainError::invalid(
                path("sealed"),
                format!("A record takes 1 to {MAX_SEALED} characters."),
            ));
        }
        admit(place, &write.kid)?;
    }
    Ok(())
}

/// Refuses data under a key that was replaced: whoever was removed may still have it.
pub(super) fn admit(place: &Place, kid: &str) -> DomainResult<()> {
    if place.kid == kid {
        return Ok(());
    }
    Err(DomainError::business_rule(
        "The encryption key was replaced. Sync, then try again.",
        "ENCRYPTION_KEY_REPLACED",
    ))
}

pub(super) fn missing() -> DomainError {
    DomainError::not_found("Space")
}

pub(super) fn full() -> DomainError {
    DomainError::conflict(
        "There is no more room for encrypted data here. Delete receipts or expenses you no longer need.",
    )
}

fn off() -> DomainError {
    DomainError::business_rule(
        "Encryption is turned off for this account.",
        "ENCRYPTION_OFF",
    )
}

/// The space of a group that people say yes to, locked.
pub(super) async fn group(work: &mut Work, id: Uuid) -> DomainResult<Space> {
    work.db
        .lock_space(id)
        .await?
        .filter(|space| space.account.is_none())
        .ok_or_else(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            kid: "now".to_owned(),
            is_manager: false,
        }
    }

    fn write(kid: &str, sealed: Option<&str>) -> Write {
        Write {
            id: Uuid::new_v4(),
            base: 0,
            kid: kid.to_owned(),
            sealed: sealed.map(str::to_owned),
        }
    }

    #[test]
    fn takes_only_the_current_key() {
        assert!(check(&place(), &[write("now", Some("x"))]).is_ok());
        assert!(check(&place(), &[write("", None)]).is_ok());
        let refused = check(&place(), &[write("before", Some("x"))]);
        assert_eq!(
            refused.err().map(|error| error.code().to_owned()),
            Some("ENCRYPTION_KEY_REPLACED".to_owned())
        );
    }

    #[test]
    fn bounds_a_batch() {
        assert!(check(&place(), &[]).is_err());
        let many: Vec<Write> = (0..=MAX_BATCH).map(|_| write("now", Some("x"))).collect();
        assert!(check(&place(), &many).is_err());
        assert!(check(&place(), &[write("now", Some(""))]).is_err());
        let long = "x".repeat(MAX_SEALED + 1);
        assert!(check(&place(), &[write("now", Some(&long))]).is_err());
        let twice = write("now", Some("x"));
        assert!(check(&place(), &[twice.clone(), twice]).is_err());
    }
}
