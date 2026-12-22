use uuid::Uuid;

use crate::domains::balance;
use crate::domains::import::{self, Bundle, Imported};
use crate::domains::person::{self, Person};
use crate::domains::sealed::SealedService;
use crate::ports::store::{Runtime, Work};
use crate::shared::errors::{DomainError, DomainResult};

/// Whether an account can be encrypted now.
#[derive(Clone, Debug)]
pub struct Readiness {
    pub is_on: bool,
    /// Names what the account can read now, to send with the switch. It is refused when anything
    /// changed since.
    pub state: String,
    /// People with an account who are in one of the person's groups, or not settled with them.
    pub blockers: Vec<Person>,
}

#[derive(Clone)]
pub struct EncryptionService {
    runtime: Runtime,
    sealed: SealedService,
}

impl EncryptionService {
    pub fn new(runtime: Runtime, sealed: SealedService) -> Self {
        Self { runtime, sealed }
    }

    pub async fn status(&self, me: Uuid) -> DomainResult<Readiness> {
        let mut work = self.runtime.snapshot().await?;
        Ok(Readiness {
            is_on: person::find(&mut work, me).await?.is_encrypted,
            state: work.db.fingerprint(me).await?,
            blockers: blockers(&mut work, me).await?,
        })
    }

    /// Deletes the readable copy of everything that is only `me`'s. What they share with other
    /// accounts outside groups stays for those.
    pub async fn turn_on(&self, me: Uuid, state: &str) -> DomainResult<()> {
        let account = self.account(me).await?;
        // Opens their space, and refuses an account without a vault.
        self.sealed.spaces(account).await?;
        let mut work = self.runtime.begin().await?;
        work.db.lock_ledger(me).await?;
        if person::find(&mut work, me).await?.is_encrypted {
            return Ok(());
        }
        let blockers = blockers(&mut work, me).await?;
        if !blockers.is_empty() {
            let names: Vec<&str> = blockers.iter().map(|person| &*person.name).collect();
            return Err(DomainError::business_rule(
                format!(
                    "You share expenses with {}, who can read them only as they are now. Leave those groups and settle up first.",
                    names.join(", ")
                ),
                "ENCRYPTION_SHARED",
            ));
        }
        if work.db.fingerprint(me).await? != state {
            return Err(DomainError::conflict(
                "Your expenses changed while they were being encrypted. Try again.",
            ));
        }
        work.db.erase_ledger(me).await?;
        work.db.set_encrypted(me, true).await?;
        work.commit().await
    }

    /// Brings back everything in `bundle` in readable form and deletes the encrypted copy.
    pub async fn turn_off(&self, me: Uuid, bundle: Bundle) -> DomainResult<Imported> {
        let account = self.account(me).await?;
        let spaces = self.sealed.alone(account).await?;
        let mut work = self.runtime.begin().await?;
        work.db.lock_ledger(me).await?;
        if !person::find(&mut work, me).await?.is_encrypted {
            return Err(DomainError::business_rule(
                "Encryption is turned off for this account.",
                "ENCRYPTION_OFF",
            ));
        }
        work.db.set_encrypted(me, false).await?;
        let imported = import::add(&mut work, me, bundle).await?;
        for space in &spaces {
            work.db.delete_space(*space).await?;
        }
        work.commit().await?;
        for space in spaces {
            self.sealed.erase(space).await?;
        }
        Ok(imported)
    }

    /// Throws away the encrypted copy of an account that is not encrypted: what a switch that was
    /// never finished left behind.
    pub async fn discard(&self, me: Uuid) -> DomainResult<()> {
        let account = self.account(me).await?;
        let person = person::find(&mut self.runtime.begin().await?, me).await?;
        if person.is_encrypted {
            return Err(DomainError::conflict(
                "Your account is encrypted. Turn encryption off instead.",
            ));
        }
        for space in self.sealed.alone(account).await? {
            self.sealed.erase(space).await?;
        }
        Ok(())
    }

    async fn account(&self, me: Uuid) -> DomainResult<Uuid> {
        person::find(&mut self.runtime.begin().await?, me)
            .await?
            .account_id
            .ok_or_else(|| DomainError::not_found("Account"))
    }
}

async fn blockers(work: &mut Work, me: Uuid) -> DomainResult<Vec<Person>> {
    let mut ids = work.db.companions(me).await?;
    let sheet = balance::sheet(work, me).await?;
    ids.extend(
        sheet
            .friends
            .iter()
            .filter(|(_, balances)| !balances.direct.is_settled())
            .map(|(id, _)| *id),
    );
    let mut people = work.db.people(&ids).await?;
    people.retain(|person| person.id != me && person.account_id.is_some());
    Ok(people)
}
