use std::collections::BTreeMap;

use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::group::{DefaultSplit, Group, GroupRepository};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use uuid::Uuid;

use crate::repositories::row::{Columns, failed, undecodable};
use crate::repositories::session::SqlxSession;

/// [`DefaultSplit`] as the `default_split` column has it.
#[derive(Deserialize, Serialize)]
struct SavedSplit {
    method: String,
    values: BTreeMap<Uuid, String>,
}

fn saved(split: Option<&DefaultSplit>) -> Option<Json<SavedSplit>> {
    split.map(|split| {
        Json(SavedSplit {
            method: split.method.as_str().to_owned(),
            values: split.values.clone(),
        })
    })
}

fn group(row: PgRow) -> sqlx::Result<Group> {
    let split = row
        .try_get::<Option<Json<SavedSplit>>, _>("default_split")?
        .map(|Json(split)| {
            Ok::<_, sqlx::Error>(DefaultSplit {
                method: split
                    .method
                    .parse()
                    .map_err(|error| undecodable("default_split", error))?,
                values: split.values,
            })
        })
        .transpose()?;
    Ok(Group {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        kind: row.parsed("kind")?,
        default_currency: row.currency("default_currency")?,
        simplify_debts: row.try_get("simplify_debts")?,
        emoji: row.try_get("emoji")?,
        color: row.try_get("color")?,
        created_by: row.try_get("created_by")?,
        archived_at: row.maybe_time("archived_at")?,
        created_at: row.time("created_at")?,
        updated_at: row.time("updated_at")?,
        default_split: split,
        members: row.try_get("members")?,
    })
}

#[async_trait]
impl GroupRepository for SqlxSession {
    async fn insert_group(&mut self, group: &Group) -> DomainResult<bool> {
        let inserted = sqlx::query(
            "INSERT INTO groups (created_at, updated_at, archived_at, id, created_by,
               simplify_debts, name, kind, default_currency, emoji, color, default_split)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(group.created_at.to_sqlx())
        .bind(group.updated_at.to_sqlx())
        .bind(group.archived_at.map(ToSqlx::to_sqlx))
        .bind(group.id)
        .bind(group.created_by)
        .bind(group.simplify_debts)
        .bind(&group.name)
        .bind(group.kind.as_str())
        .bind(group.default_currency)
        .bind(&group.emoji)
        .bind(&group.color)
        .bind(saved(group.default_split.as_ref()))
        .execute(self.db())
        .await
        .map_err(failed("database.groups.insert.failed"))?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn group(&mut self, id: Uuid) -> DomainResult<Option<Group>> {
        sqlx::query(
            "SELECT g.*, ARRAY(SELECT m.person_id FROM group_members m
               WHERE m.group_id = g.id AND m.left_at IS NULL
               ORDER BY m.joined_at, m.person_id) AS members
             FROM groups g WHERE g.id = $1",
        )
        .bind(id)
        .try_map(group)
        .fetch_optional(self.db())
        .await
        .map_err(failed("database.groups.find.failed"))
    }

    // The lock comes first and on its own: a statement that waited for it would still see the
    // members from before the wait.
    async fn lock_group(&mut self, id: Uuid) -> DomainResult<Option<Group>> {
        sqlx::query("SELECT 1 FROM groups WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.groups.lock.failed"))?;
        self.group(id).await
    }

    async fn hold_group(&mut self, id: Uuid) -> DomainResult<Option<Group>> {
        sqlx::query("SELECT 1 FROM groups WHERE id = $1 FOR KEY SHARE")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.groups.hold.failed"))?;
        self.group(id).await
    }

    async fn update_group(&mut self, group: &Group) -> DomainResult<()> {
        sqlx::query(
            "UPDATE groups SET updated_at = $2, archived_at = $3, simplify_debts = $4, name = $5,
               kind = $6, default_currency = $7, emoji = $8, color = $9, default_split = $10
             WHERE id = $1",
        )
        .bind(group.id)
        .bind(group.updated_at.to_sqlx())
        .bind(group.archived_at.map(ToSqlx::to_sqlx))
        .bind(group.simplify_debts)
        .bind(&group.name)
        .bind(group.kind.as_str())
        .bind(group.default_currency)
        .bind(&group.emoji)
        .bind(&group.color)
        .bind(saved(group.default_split.as_ref()))
        .execute(self.db())
        .await
        .map_err(failed("database.groups.update.failed"))?;
        Ok(())
    }

    async fn delete_group(&mut self, id: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM groups WHERE id = $1")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.groups.delete.failed"))?;
        Ok(())
    }

    async fn groups_of(&mut self, person: Uuid, archived: bool) -> DomainResult<Vec<Group>> {
        sqlx::query(
            "SELECT g.*, ARRAY(SELECT m.person_id FROM group_members m
               WHERE m.group_id = g.id AND m.left_at IS NULL
               ORDER BY m.joined_at, m.person_id) AS members
             FROM groups g JOIN group_members me ON me.group_id = g.id
             WHERE me.person_id = $1 AND me.left_at IS NULL AND (g.archived_at IS NOT NULL) = $2
             ORDER BY g.updated_at DESC, g.id",
        )
        .bind(person)
        .bind(archived)
        .try_map(group)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.groups.list.failed"))
    }

    async fn joined_groups(&mut self, person: Uuid) -> DomainResult<u32> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("joined-groups:{person}"))
            .execute(self.db())
            .await
            .map_err(failed("database.groups.hold-count.failed"))?;
        sqlx::query(
            "SELECT count(*) AS count FROM group_members WHERE person_id = $1 AND left_at IS NULL",
        )
        .bind(person)
        .try_map(|row: PgRow| row.unsigned("count"))
        .fetch_one(self.db())
        .await
        .map_err(failed("database.groups.count.failed"))
    }

    async fn add_member(&mut self, group: Uuid, person: Uuid, now: Timestamp) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO group_members (joined_at, group_id, person_id) VALUES ($1, $2, $3)
             ON CONFLICT (group_id, person_id)
             DO UPDATE SET left_at = NULL, joined_at = EXCLUDED.joined_at",
        )
        .bind(now.to_sqlx())
        .bind(group)
        .bind(person)
        .execute(self.db())
        .await
        .map_err(failed("database.groups.add-member.failed"))?;
        Ok(())
    }

    async fn remove_member(
        &mut self,
        group: Uuid,
        person: Uuid,
        now: Timestamp,
    ) -> DomainResult<()> {
        sqlx::query("UPDATE group_members SET left_at = $1 WHERE group_id = $2 AND person_id = $3")
            .bind(now.to_sqlx())
            .bind(group)
            .bind(person)
            .execute(self.db())
            .await
            .map_err(failed("database.groups.remove-member.failed"))?;
        Ok(())
    }
}
