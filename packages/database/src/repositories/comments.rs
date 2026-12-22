use async_trait::async_trait;
use fairshare_core::domains::expense::{Comment, CommentRepository};
use fairshare_core::{DomainResult, PaginatedResult, PaginationOptions};
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

fn comment(row: PgRow) -> sqlx::Result<Comment> {
    Ok(Comment {
        id: row.try_get("id")?,
        expense: row.try_get("expense_id")?,
        person: row.try_get("person_id")?,
        body: row.try_get("body")?,
        created_at: row.time("created_at")?,
    })
}

#[async_trait]
impl CommentRepository for SqlxSession {
    async fn insert_comment(&mut self, comment: &Comment) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO comments (created_at, id, expense_id, person_id, body)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(comment.created_at.to_sqlx())
        .bind(comment.id)
        .bind(comment.expense)
        .bind(comment.person)
        .bind(&comment.body)
        .execute(self.db())
        .await
        .map_err(failed("database.comments.insert.failed"))?;
        Ok(())
    }

    async fn comment(&mut self, id: Uuid) -> DomainResult<Option<Comment>> {
        sqlx::query("SELECT * FROM comments WHERE id = $1")
            .bind(id)
            .try_map(comment)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.comments.find.failed"))
    }

    async fn comments(
        &mut self,
        expense: Uuid,
        page: PaginationOptions,
    ) -> DomainResult<PaginatedResult<Comment>> {
        let total = sqlx::query("SELECT count(*) AS total FROM comments WHERE expense_id = $1")
            .bind(expense)
            .try_map(|row: PgRow| row.unsigned("total"))
            .fetch_one(self.db())
            .await
            .map_err(failed("database.comments.count.failed"))?;
        let items = sqlx::query(
            "SELECT * FROM comments WHERE expense_id = $1 ORDER BY created_at, id
             LIMIT $2 OFFSET $3",
        )
        .bind(expense)
        .bind(page.limit.map(i64::from))
        .bind(i64::from(page.offset))
        .try_map(comment)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.comments.list.failed"))?;
        Ok(PaginatedResult { items, total })
    }

    async fn delete_comment(&mut self, id: Uuid) -> DomainResult<()> {
        sqlx::query("DELETE FROM comments WHERE id = $1")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.comments.delete.failed"))?;
        Ok(())
    }
}
