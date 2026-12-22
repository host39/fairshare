use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::invite::{Invite, InviteRepository};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::row::{Columns, failed, undecodable};
use crate::repositories::session::SqlxSession;

fn invite(row: PgRow) -> sqlx::Result<Invite> {
    let hash: &[u8] = row.try_get("token_hash")?;
    Ok(Invite {
        id: row.try_get("id")?,
        group: row.try_get("group_id")?,
        created_by: row.try_get("created_by")?,
        token_hash: hash
            .try_into()
            .map_err(|error: std::array::TryFromSliceError| undecodable("token_hash", error))?,
        expires_at: row.time("expires_at")?,
        created_at: row.time("created_at")?,
    })
}

#[async_trait]
impl InviteRepository for SqlxSession {
    async fn insert_invite(&mut self, invite: &Invite) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO group_invites (created_at, expires_at, id, group_id, created_by,
               token_hash)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(invite.created_at.to_sqlx())
        .bind(invite.expires_at.to_sqlx())
        .bind(invite.id)
        .bind(invite.group)
        .bind(invite.created_by)
        .bind(&invite.token_hash[..])
        .execute(self.db())
        .await
        .map_err(failed("database.invites.insert.failed"))?;
        Ok(())
    }

    async fn invite_by_hash(&mut self, hash: &[u8; 32]) -> DomainResult<Option<Invite>> {
        sqlx::query("SELECT * FROM group_invites WHERE token_hash = $1")
            .bind(&hash[..])
            .try_map(invite)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.invites.find.failed"))
    }

    async fn invites(&mut self, group: Uuid, now: Timestamp) -> DomainResult<Vec<Invite>> {
        sqlx::query(
            "SELECT * FROM group_invites WHERE group_id = $1 AND expires_at > $2
             ORDER BY created_at DESC, id",
        )
        .bind(group)
        .bind(now.to_sqlx())
        .try_map(invite)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.invites.list.failed"))
    }

    async fn delete_invite(&mut self, group: Uuid, id: Uuid) -> DomainResult<bool> {
        let deleted = sqlx::query("DELETE FROM group_invites WHERE id = $1 AND group_id = $2")
            .bind(id)
            .bind(group)
            .execute(self.db())
            .await
            .map_err(failed("database.invites.delete.failed"))?;
        Ok(deleted.rows_affected() == 1)
    }

    async fn purge_invites(&mut self, now: Timestamp) -> DomainResult<()> {
        sqlx::query("DELETE FROM group_invites WHERE expires_at <= $1")
            .bind(now.to_sqlx())
            .execute(self.db())
            .await
            .map_err(failed("database.invites.purge.failed"))?;
        Ok(())
    }
}
