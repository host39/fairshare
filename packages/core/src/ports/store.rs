//! The database as the services see it.
//!
//! Every use case runs in one [`Work`]: a transaction, the time it runs at, and the messages to
//! send once it is saved. Dropping it without [`Work::commit`] undoes everything.

use std::sync::Arc;

use async_trait::async_trait;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, Unit};

use crate::domains::activity::ActivityRepository;
use crate::domains::balance::LedgerRepository;
use crate::domains::category::CategoryRepository;
use crate::domains::encryption::EncryptionRepository;
use crate::domains::expense::{CommentRepository, ExpenseRepository};
use crate::domains::friend::FriendRepository;
use crate::domains::group::GroupRepository;
use crate::domains::invite::InviteRepository;
use crate::domains::person::PersonRepository;
use crate::domains::push::PushRepository;
use crate::domains::rates::RateRepository;
use crate::domains::receipt::ReceiptRepository;
use crate::domains::reminder::ReminderRepository;
use crate::domains::sealed::SealedRepository;
use crate::domains::signup::SignupRepository;
use crate::domains::stats::StatsRepository;
use crate::ports::clock::Clock;
use crate::ports::notifier::{Notification, Notifier};
use crate::shared::errors::DomainResult;

#[async_trait]
pub trait Store: Send + Sync {
    async fn begin(&self) -> DomainResult<Box<dyn Session>>;
    /// A session whose reads all see the database as it was at the first one.
    async fn snapshot(&self) -> DomainResult<Box<dyn Session>>;
}

/// One database transaction, with every repository.
#[async_trait]
pub trait Session:
    ActivityRepository
    + CategoryRepository
    + CommentRepository
    + EncryptionRepository
    + ExpenseRepository
    + FriendRepository
    + GroupRepository
    + InviteRepository
    + LedgerRepository
    + PersonRepository
    + PushRepository
    + RateRepository
    + ReceiptRepository
    + ReminderRepository
    + SealedRepository
    + SignupRepository
    + StatsRepository
    + Send
{
    /// Takes the lock named `key` until the transaction ends. `false` when another transaction
    /// holds it.
    async fn try_lock(&mut self, key: &str) -> DomainResult<bool>;
    /// Uses one of the `limit` units `key` has per `window`, which starts with the first use.
    /// `false`, and nothing used, when none is left.
    async fn take(
        &mut self,
        key: &str,
        limit: u32,
        window: SignedDuration,
        now: Timestamp,
    ) -> DomainResult<bool>;
    /// Forgets the quotas whose window ended.
    async fn purge_quotas(&mut self, now: Timestamp) -> DomainResult<()>;
    async fn commit(self: Box<Self>) -> DomainResult<()>;
}

/// What every service needs.
#[derive(Clone)]
pub struct Runtime {
    pub store: Arc<dyn Store>,
    pub notifier: Arc<dyn Notifier>,
    pub clock: Arc<dyn Clock>,
    /// What the host calls this server.
    pub app_name: Arc<str>,
    /// Where the app is reached, without a slash at the end.
    pub base_url: Arc<str>,
}

impl Runtime {
    pub async fn begin(&self) -> DomainResult<Work> {
        Ok(self.work(self.store.begin().await?))
    }

    /// A [`Work`] whose reads agree with each other.
    pub async fn snapshot(&self) -> DomainResult<Work> {
        Ok(self.work(self.store.snapshot().await?))
    }

    /// The time, as finely as the database keeps it.
    pub fn now(&self) -> Timestamp {
        let now = self.clock.now();
        now.round(Unit::Microsecond).unwrap_or(now)
    }

    fn work(&self, db: Box<dyn Session>) -> Work {
        Work {
            db,
            now: self.now(),
            quiet: false,
            runtime: self.clone(),
            outbox: Vec::new(),
        }
    }
}

/// One use case in progress.
pub struct Work {
    pub db: Box<dyn Session>,
    pub now: Timestamp,
    /// Sends no messages, for an import of someone's history.
    pub quiet: bool,
    runtime: Runtime,
    outbox: Vec<Notification>,
}

impl Work {
    /// The date in UTC.
    pub fn today(&self) -> Date {
        self.now.to_zoned(TimeZone::UTC).date()
    }

    pub fn app_name(&self) -> &str {
        &self.runtime.app_name
    }

    pub fn link(&self, path: &str) -> String {
        format!("{}{path}", self.runtime.base_url)
    }

    /// Sends `notification` once the work is saved.
    pub fn notify(&mut self, notification: Notification) {
        if !self.quiet {
            self.outbox.push(notification);
        }
    }

    /// Saves everything, then sends the messages.
    pub async fn commit(self) -> DomainResult<()> {
        self.db.commit().await?;
        if !self.outbox.is_empty() {
            self.runtime.notifier.notify(self.outbox).await;
        }
        Ok(())
    }
}
