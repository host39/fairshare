//! Work the server does by itself: recurring expenses, exchange rates and clean-up.

use std::time::Duration;

use fairshare_core::{DomainError, DomainResult};
use rsauth::RsAuth;
use tokio::task::JoinHandle;

use crate::config::Services;

const INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Bounds one run. Each pass takes on a batch of due series.
const MAX_PASSES: usize = 50;

#[derive(Clone)]
pub struct Jobs {
    pub services: Services,
    pub auth: RsAuth,
}

impl Jobs {
    /// Runs every job now and then every quarter of an hour. Several servers on one database may
    /// do so at once: each due expense is claimed in the database first.
    pub fn start(self) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(INTERVAL);
            loop {
                ticks.tick().await;
                self.run().await;
            }
        })
    }

    /// One run. A job that fails is logged and leaves the others alone.
    pub async fn run(&self) {
        let services = &self.services;
        self.recurring().await;
        // Rates only help drafts, so an outage is no error.
        if let Err(error) = services.rates.refresh().await {
            tracing::warn!(error = %error, "jobs.rates.failed");
        }
        report("accounts", self.purge_accounts().await);
        report("invites", self.purge_invites().await);
        report("join-requests", services.signup.clean_up().await);
        report("receipts", services.receipts.clean_up().await);
        report("sealed", services.sealed.clean_up().await);
        report("quotas", self.purge_quotas().await);
    }

    async fn recurring(&self) {
        for _ in 0..MAX_PASSES {
            match self.services.expenses.run_recurring().await {
                Ok(pass) => {
                    for (id, error) in &pass.skipped {
                        tracing::error!(expense_id = %id, error = ?error, "jobs.recurring.skipped");
                    }
                    if pass.copies > 0 {
                        tracing::info!(count = pass.copies, "jobs.recurring.created");
                    }
                    if pass.series == 0 {
                        return;
                    }
                }
                Err(error) => return report("recurring", Err(error)),
            }
        }
        tracing::warn!(passes = MAX_PASSES, "jobs.recurring.capped");
    }

    async fn purge_accounts(&self) -> DomainResult<()> {
        self.auth
            .service()
            .purge()
            .await
            .map(|_| ())
            .map_err(|error| DomainError::internal("jobs.accounts.purge.failed", error))
    }

    async fn purge_invites(&self) -> DomainResult<()> {
        let mut work = self.services.runtime.begin().await?;
        let now = work.now;
        work.db.purge_invites(now).await?;
        work.commit().await
    }

    async fn purge_quotas(&self) -> DomainResult<()> {
        let mut work = self.services.runtime.begin().await?;
        let now = work.now;
        work.db.purge_quotas(now).await?;
        work.commit().await
    }
}

fn report(job: &str, result: DomainResult<()>) {
    if let Err(error) = result {
        tracing::error!(job, error = ?error, "jobs.run.failed");
    }
}
