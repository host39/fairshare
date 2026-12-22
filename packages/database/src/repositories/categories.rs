use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::category::{Category, CategoryRepository};
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::expenses::visible;
use crate::repositories::people::hold_counts;
use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

fn category(row: PgRow) -> sqlx::Result<Category> {
    Ok(Category {
        id: row.try_get("id")?,
        owner: row.try_get("owner_id")?,
        name: row.try_get("name")?,
        icon: row.try_get("icon")?,
        group: row.try_get("group_name")?,
        created_at: row.time("created_at")?,
        updated_at: row.time("updated_at")?,
        deleted_at: row.maybe_time("deleted_at")?,
    })
}

#[async_trait]
impl CategoryRepository for SqlxSession {
    async fn insert_category(&mut self, category: &Category) -> DomainResult<bool> {
        let inserted = sqlx::query(
            "INSERT INTO categories (created_at, updated_at, deleted_at, owner_id, id, name, icon,
               group_name)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (id) DO NOTHING",
        )
        .bind(category.created_at.to_sqlx())
        .bind(category.updated_at.to_sqlx())
        .bind(category.deleted_at.map(ToSqlx::to_sqlx))
        .bind(category.owner)
        .bind(&category.id)
        .bind(&category.name)
        .bind(&category.icon)
        .bind(&category.group)
        .execute(self.db())
        .await
        .map_err(failed("database.categories.insert.failed"))?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn category(&mut self, id: &str) -> DomainResult<Option<Category>> {
        sqlx::query("SELECT * FROM categories WHERE id = $1")
            .bind(id)
            .try_map(category)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.categories.find.failed"))
    }

    async fn update_category(&mut self, category: &Category) -> DomainResult<()> {
        sqlx::query(
            "UPDATE categories SET updated_at = $2, deleted_at = $3, name = $4, icon = $5,
               group_name = $6
             WHERE id = $1",
        )
        .bind(&category.id)
        .bind(category.updated_at.to_sqlx())
        .bind(category.deleted_at.map(ToSqlx::to_sqlx))
        .bind(&category.name)
        .bind(&category.icon)
        .bind(&category.group)
        .execute(self.db())
        .await
        .map_err(failed("database.categories.update.failed"))?;
        Ok(())
    }

    async fn owned_categories(&mut self, owner: Uuid) -> DomainResult<usize> {
        hold_counts(self.db(), owner).await?;
        sqlx::query(
            "SELECT count(*) AS count FROM categories WHERE owner_id = $1 AND deleted_at IS NULL",
        )
        .bind(owner)
        .try_map(|row: PgRow| row.unsigned("count"))
        .fetch_one(self.db())
        .await
        .map_err(failed("database.categories.count.failed"))
    }

    async fn visible_categories(&mut self, person: Uuid) -> DomainResult<Vec<Category>> {
        sqlx::query(concat!(
            "SELECT * FROM categories
             WHERE deleted_at IS NULL AND (owner_id = $1 OR id IN (
               SELECT e.category FROM expenses e WHERE e.category LIKE 'custom.%' AND ",
            visible!(),
            ")) ORDER BY lower(name), id"
        ))
        .bind(person)
        .try_map(category)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.categories.list.failed"))
    }

    async fn categories(&mut self, ids: &[String]) -> DomainResult<Vec<Category>> {
        sqlx::query("SELECT * FROM categories WHERE id = ANY($1) AND deleted_at IS NULL")
            .bind(ids)
            .try_map(category)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.categories.find-many.failed"))
    }
}
