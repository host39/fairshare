use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::sealed::{File, Invitation, Member, Record, SealedRepository, Space};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::row::{Columns, failed, undecodable};
use crate::repositories::session::SqlxSession;

fn space(row: PgRow) -> sqlx::Result<Space> {
    Ok(Space {
        id: row.try_get("id")?,
        account: row.try_get("account_id")?,
        revision: row.try_get("revision")?,
        records: row.try_get("records")?,
        size: row.try_get("size")?,
        created_at: row.time("created_at")?,
    })
}

fn record(row: PgRow) -> sqlx::Result<Record> {
    Ok(Record {
        id: row.try_get("id")?,
        space: row.try_get("space_id")?,
        version: row.try_get("version")?,
        revision: row.try_get("revision")?,
        author: row.try_get("author_id")?,
        kid: row.try_get("kid")?,
        sealed: row.try_get("sealed")?,
        updated_at: row.time("updated_at")?,
    })
}

fn file(row: PgRow) -> sqlx::Result<File> {
    Ok(File {
        id: row.try_get("id")?,
        space: row.try_get("space_id")?,
        size: row.try_get("size")?,
        key: row.try_get("storage_key")?,
        created_at: row.time("created_at")?,
    })
}

fn invitation(row: PgRow) -> sqlx::Result<Invitation> {
    let hash: &[u8] = row.try_get("token_hash")?;
    Ok(Invitation {
        space: row.try_get("space_id")?,
        created_by: row.try_get("created_by")?,
        token_hash: hash
            .try_into()
            .map_err(|error: std::array::TryFromSliceError| undecodable("token_hash", error))?,
        expires_at: row.time("expires_at")?,
        created_at: row.time("created_at")?,
    })
}

fn member(row: PgRow) -> sqlx::Result<Member> {
    Ok(Member {
        space: row.try_get("space_id")?,
        account: row.try_get("account_id")?,
        joined_at: row.time("joined_at")?,
    })
}

#[async_trait]
impl SealedRepository for SqlxSession {
    async fn insert_space(&mut self, space: &Space) -> DomainResult<bool> {
        let inserted = sqlx::query(
            "INSERT INTO sealed_spaces (created_at, revision, records, size, id, account_id)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
        )
        .bind(space.created_at.to_sqlx())
        .bind(space.revision)
        .bind(space.records)
        .bind(space.size)
        .bind(space.id)
        .bind(space.account)
        .execute(self.db())
        .await
        .map_err(failed("database.sealed.spaces.insert.failed"))?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn space(&mut self, id: Uuid) -> DomainResult<Option<Space>> {
        sqlx::query("SELECT * FROM sealed_spaces WHERE id = $1")
            .bind(id)
            .try_map(space)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.sealed.spaces.find.failed"))
    }

    async fn lock_space(&mut self, id: Uuid) -> DomainResult<Option<Space>> {
        sqlx::query("SELECT * FROM sealed_spaces WHERE id = $1 FOR UPDATE")
            .bind(id)
            .try_map(space)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.sealed.spaces.lock.failed"))
    }

    async fn update_space(&mut self, space: &Space) -> DomainResult<()> {
        sqlx::query(
            "UPDATE sealed_spaces SET revision = $2, records = $3, size = $4 WHERE id = $1",
        )
        .bind(space.id)
        .bind(space.revision)
        .bind(space.records)
        .bind(space.size)
        .execute(self.db())
        .await
        .map_err(failed("database.sealed.spaces.update.failed"))?;
        Ok(())
    }

    async fn delete_space(&mut self, id: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM sealed_spaces WHERE id = $1")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.sealed.spaces.delete.failed"))?;
        Ok(())
    }

    async fn spaces(&mut self, account: Uuid) -> DomainResult<Vec<Space>> {
        sqlx::query(
            "SELECT * FROM sealed_spaces s WHERE s.account_id = $1
               OR EXISTS (SELECT 1 FROM sealed_members m
                 WHERE m.space_id = s.id AND m.account_id = $1)
             ORDER BY s.created_at, s.id",
        )
        .bind(account)
        .try_map(space)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.sealed.spaces.list.failed"))
    }

    async fn abandoned_spaces(&mut self, limit: u32) -> DomainResult<Vec<Uuid>> {
        sqlx::query_scalar(
            "SELECT id FROM sealed_spaces s WHERE s.account_id IS NULL
               AND NOT EXISTS (SELECT 1 FROM sealed_members m WHERE m.space_id = s.id)
             LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(self.db())
        .await
        .map_err(failed("database.sealed.spaces.abandoned.failed"))
    }

    async fn records(&mut self, space: Uuid, ids: &[Uuid]) -> DomainResult<Vec<Record>> {
        sqlx::query("SELECT * FROM sealed_records WHERE space_id = $1 AND id = ANY($2)")
            .bind(space)
            .bind(ids)
            .try_map(record)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.sealed.records.find.failed"))
    }

    async fn records_after(
        &mut self,
        space: Uuid,
        revision: i64,
        limit: usize,
    ) -> DomainResult<Vec<Record>> {
        sqlx::query(
            "SELECT * FROM sealed_records WHERE space_id = $1 AND revision > $2
             ORDER BY revision LIMIT $3",
        )
        .bind(space)
        .bind(revision)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .try_map(record)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.sealed.records.list.failed"))
    }

    async fn save_records(&mut self, records: &[Record]) -> DomainResult<()> {
        for record in records {
            sqlx::query(
                "INSERT INTO sealed_records (updated_at, version, revision, space_id, id,
                   author_id, kid, sealed)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (space_id, id) DO UPDATE SET updated_at = $1, version = $2,
                   revision = $3, author_id = $6, kid = $7, sealed = $8",
            )
            .bind(record.updated_at.to_sqlx())
            .bind(record.version)
            .bind(record.revision)
            .bind(record.space)
            .bind(record.id)
            .bind(record.author)
            .bind(&record.kid)
            .bind(&record.sealed)
            .execute(self.db())
            .await
            .map_err(failed("database.sealed.records.save.failed"))?;
        }
        Ok(())
    }

    async fn insert_file(&mut self, file: &File) -> DomainResult<bool> {
        let inserted = sqlx::query(
            "INSERT INTO sealed_files (created_at, size, id, space_id, storage_key)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(file.created_at.to_sqlx())
        .bind(file.size)
        .bind(file.id)
        .bind(file.space)
        .bind(&file.key)
        .execute(self.db())
        .await
        .map_err(failed("database.sealed.files.insert.failed"))?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn file(&mut self, space: Uuid, id: Uuid) -> DomainResult<Option<File>> {
        sqlx::query("SELECT * FROM sealed_files WHERE space_id = $1 AND id = $2")
            .bind(space)
            .bind(id)
            .try_map(file)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.sealed.files.find.failed"))
    }

    async fn orphaned_files(&mut self, limit: u32) -> DomainResult<Vec<File>> {
        sqlx::query("SELECT * FROM sealed_files WHERE space_id IS NULL LIMIT $1")
            .bind(i64::from(limit))
            .try_map(file)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.sealed.files.orphaned.failed"))
    }

    async fn delete_file(&mut self, id: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM sealed_files WHERE id = $1")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.sealed.files.delete.failed"))?;
        Ok(())
    }

    async fn insert_member(&mut self, member: Member) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO sealed_members (joined_at, space_id, account_id)
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(member.joined_at.to_sqlx())
        .bind(member.space)
        .bind(member.account)
        .execute(self.db())
        .await
        .map_err(failed("database.sealed.members.insert.failed"))?;
        Ok(())
    }

    async fn members(&mut self, space: Uuid) -> DomainResult<Vec<Member>> {
        sqlx::query(
            "SELECT * FROM sealed_members WHERE space_id = $1 ORDER BY joined_at, account_id",
        )
        .bind(space)
        .try_map(member)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.sealed.members.list.failed"))
    }

    async fn delete_member(&mut self, space: Uuid, account: Uuid) -> DomainResult<bool> {
        let deleted =
            sqlx::query("DELETE FROM sealed_members WHERE space_id = $1 AND account_id = $2")
                .bind(space)
                .bind(account)
                .execute(self.db())
                .await
                .map_err(failed("database.sealed.members.delete.failed"))?;
        Ok(deleted.rows_affected() == 1)
    }

    async fn insert_invitation(&mut self, invitation: &Invitation) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO sealed_invitations (created_at, expires_at, space_id, created_by,
               token_hash)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (space_id, created_by) DO UPDATE SET created_at = $1, expires_at = $2,
               token_hash = $5",
        )
        .bind(invitation.created_at.to_sqlx())
        .bind(invitation.expires_at.to_sqlx())
        .bind(invitation.space)
        .bind(invitation.created_by)
        .bind(&invitation.token_hash[..])
        .execute(self.db())
        .await
        .map_err(failed("database.sealed.invitations.insert.failed"))?;
        Ok(())
    }

    async fn invitation(&mut self, hash: &[u8; 32]) -> DomainResult<Option<Invitation>> {
        sqlx::query("SELECT * FROM sealed_invitations WHERE token_hash = $1")
            .bind(&hash[..])
            .try_map(invitation)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.sealed.invitations.find.failed"))
    }

    async fn delete_invitations(&mut self, space: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM sealed_invitations WHERE space_id = $1")
            .bind(space)
            .execute(self.db())
            .await
            .map_err(failed("database.sealed.invitations.delete.failed"))?;
        Ok(())
    }

    async fn purge_invitations(&mut self, now: Timestamp) -> DomainResult<()> {
        sqlx::query("DELETE FROM sealed_invitations WHERE expires_at <= $1")
            .bind(now.to_sqlx())
            .execute(self.db())
            .await
            .map_err(failed("database.sealed.invitations.purge.failed"))?;
        Ok(())
    }
}
