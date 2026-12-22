use async_trait::async_trait;
use fairshare_core::{DomainResult, Session, Store};
use jiff::{SignedDuration, Timestamp};
use sqlx::postgres::PgConnection;
use sqlx::{Postgres, Transaction};

use crate::repositories::quotas;
use crate::repositories::row::failed;
use crate::types::DbPool;

#[derive(Clone)]
pub struct SqlxStore {
    pool: DbPool,
}

impl SqlxStore {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl Store for SqlxStore {
    async fn begin(&self) -> DomainResult<Box<dyn Session>> {
        let transaction = self.pool.begin().await;
        Ok(Box::new(SqlxSession {
            transaction: transaction.map_err(failed("database.session.begin.failed"))?,
        }))
    }

    async fn snapshot(&self) -> DomainResult<Box<dyn Session>> {
        let transaction = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .await;
        Ok(Box::new(SqlxSession {
            transaction: transaction.map_err(failed("database.session.snapshot.failed"))?,
        }))
    }
}

/// One transaction. Dropping it undoes everything.
pub struct SqlxSession {
    transaction: Transaction<'static, Postgres>,
}

impl SqlxSession {
    pub(crate) fn db(&mut self) -> &mut PgConnection {
        &mut self.transaction
    }
}

#[async_trait]
impl Session for SqlxSession {
    async fn try_lock(&mut self, key: &str) -> DomainResult<bool> {
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(key)
            .fetch_one(self.db())
            .await
            .map_err(failed("database.session.lock.failed"))
    }

    async fn take(
        &mut self,
        key: &str,
        limit: u32,
        window: SignedDuration,
        now: Timestamp,
    ) -> DomainResult<bool> {
        quotas::take(self.db(), key, limit, now, now + window).await
    }

    async fn purge_quotas(&mut self, now: Timestamp) -> DomainResult<()> {
        quotas::purge(self.db(), now).await
    }

    async fn commit(self: Box<Self>) -> DomainResult<()> {
        self.transaction
            .commit()
            .await
            .map_err(failed("database.session.commit.failed"))
    }
}
