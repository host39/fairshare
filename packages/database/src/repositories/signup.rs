use async_trait::async_trait;
use fairshare_core::domains::signup::{
    JoinRequest, Policy, Settings, SignupRepository, Status, Waiting,
};
use fairshare_core::{DomainResult, PaginatedResult, PaginationOptions};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

fn request(row: PgRow) -> sqlx::Result<JoinRequest> {
    let decided_by: Option<Uuid> = row.try_get("decided_by")?;
    Ok(JoinRequest {
        id: row.try_get("id")?,
        account: row.try_get("account_id")?,
        email: row.try_get("email")?,
        name: row.try_get("name")?,
        status: row.parsed("status")?,
        requested_at: row.time("requested_at")?,
        decided: row.maybe_time("decided_at")?.zip(decided_by),
    })
}

#[async_trait]
impl SignupRepository for SqlxSession {
    async fn signup_settings(&mut self) -> DomainResult<Option<Settings>> {
        sqlx::query("SELECT * FROM signup_settings")
            .try_map(|row: PgRow| {
                Ok(Settings {
                    policy: Policy {
                        mode: row.parsed("mode")?,
                        allowed: row.try_get("allowed")?,
                    },
                    updated: Some((row.time("updated_at")?, row.try_get("updated_by")?)),
                })
            })
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.signup.settings.failed"))
    }

    async fn save_signup_settings(&mut self, settings: &Settings) -> DomainResult<()> {
        let (at, by) = settings.updated.unzip();
        sqlx::query(
            "INSERT INTO signup_settings (updated_at, updated_by, mode, allowed)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET updated_at = EXCLUDED.updated_at,
               updated_by = EXCLUDED.updated_by, mode = EXCLUDED.mode, allowed = EXCLUDED.allowed",
        )
        .bind(at.map(ToSqlx::to_sqlx))
        .bind(by)
        .bind(settings.policy.mode.as_str())
        .bind(&settings.policy.allowed)
        .execute(self.db())
        .await
        .map_err(failed("database.signup.save-settings.failed"))?;
        Ok(())
    }

    async fn insert_join_request(&mut self, request: &JoinRequest) -> DomainResult<bool> {
        let (at, by) = request.decided.unzip();
        let inserted = sqlx::query(
            "INSERT INTO join_requests (requested_at, decided_at, id, account_id, decided_by,
               email, name, status)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (account_id) DO NOTHING",
        )
        .bind(request.requested_at.to_sqlx())
        .bind(at.map(ToSqlx::to_sqlx))
        .bind(request.id)
        .bind(request.account)
        .bind(by)
        .bind(&request.email)
        .bind(&request.name)
        .bind(request.status.as_str())
        .execute(self.db())
        .await
        .map_err(failed("database.signup.insert-request.failed"))?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn lock_join_request(&mut self, id: Uuid) -> DomainResult<Option<JoinRequest>> {
        sqlx::query("SELECT * FROM join_requests WHERE id = $1 FOR UPDATE")
            .bind(id)
            .try_map(request)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.signup.lock-request.failed"))
    }

    async fn join_request_of(&mut self, account: Uuid) -> DomainResult<Option<JoinRequest>> {
        sqlx::query("SELECT * FROM join_requests WHERE account_id = $1")
            .bind(account)
            .try_map(request)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.signup.find-request.failed"))
    }

    async fn update_join_request(&mut self, request: &JoinRequest) -> DomainResult<()> {
        let (at, by) = request.decided.unzip();
        sqlx::query(
            "UPDATE join_requests SET decided_at = $2, decided_by = $3, email = $4, name = $5,
               status = $6
             WHERE id = $1",
        )
        .bind(request.id)
        .bind(at.map(ToSqlx::to_sqlx))
        .bind(by)
        .bind(&request.email)
        .bind(&request.name)
        .bind(request.status.as_str())
        .execute(self.db())
        .await
        .map_err(failed("database.signup.update-request.failed"))?;
        Ok(())
    }

    async fn join_requests(
        &mut self,
        status: Status,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<JoinRequest>> {
        let total = sqlx::query("SELECT count(*) AS total FROM join_requests WHERE status = $1")
            .bind(status.as_str())
            .try_map(|row: PgRow| row.unsigned("total"))
            .fetch_one(self.db())
            .await
            .map_err(failed("database.signup.count-requests.failed"))?;
        let items = sqlx::query(
            "SELECT * FROM join_requests WHERE status = $1 ORDER BY requested_at DESC, id
             LIMIT $2 OFFSET $3",
        )
        .bind(status.as_str())
        .bind(page.limit.map(i64::from))
        .bind(i64::from(page.offset))
        .try_map(request)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.signup.list-requests.failed"))?;
        Ok(PaginatedResult { items, total })
    }

    async fn waiting_requests(&mut self) -> DomainResult<Waiting> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('join-requests', 0))")
            .execute(self.db())
            .await
            .map_err(failed("database.signup.hold-queue.failed"))?;
        sqlx::query(
            "SELECT count(*) AS count, max(requested_at) AS latest FROM join_requests
             WHERE status = $1",
        )
        .bind(Status::Pending.as_str())
        .try_map(|row: PgRow| {
            Ok(Waiting {
                count: row.unsigned("count")?,
                latest: row.maybe_time("latest")?,
            })
        })
        .fetch_one(self.db())
        .await
        .map_err(failed("database.signup.waiting.failed"))
    }

    async fn purge_join_requests(&mut self, cutoff: Timestamp) -> DomainResult<()> {
        sqlx::query("DELETE FROM join_requests WHERE status = $1 AND requested_at < $2")
            .bind(Status::Pending.as_str())
            .bind(cutoff.to_sqlx())
            .execute(self.db())
            .await
            .map_err(failed("database.signup.purge-requests.failed"))?;
        Ok(())
    }
}
