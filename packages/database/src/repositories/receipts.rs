use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::receipt::{PendingReceipts, Receipt, ReceiptRepository};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::expenses::visible;
use crate::repositories::people::hold_counts;
use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

fn receipt(row: PgRow) -> sqlx::Result<Receipt> {
    Ok(Receipt {
        id: row.try_get("id")?,
        uploaded_by: row.try_get("uploaded_by")?,
        image: row.parsed("content_type")?,
        size: row.unsigned("size")?,
        key: row.try_get("storage_key")?,
        created_at: row.time("created_at")?,
    })
}

#[async_trait]
impl ReceiptRepository for SqlxSession {
    async fn insert_receipt(&mut self, receipt: &Receipt) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO receipts (created_at, size, id, uploaded_by, content_type, storage_key)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(receipt.created_at.to_sqlx())
        .bind(i64::try_from(receipt.size).unwrap_or(i64::MAX))
        .bind(receipt.id)
        .bind(receipt.uploaded_by)
        .bind(receipt.image.content_type())
        .bind(&receipt.key)
        .execute(self.db())
        .await
        .map_err(failed("database.receipts.insert.failed"))?;
        Ok(())
    }

    async fn receipt(&mut self, id: Uuid, person: Uuid) -> DomainResult<Option<Receipt>> {
        sqlx::query(concat!(
            "SELECT * FROM receipts r WHERE r.id = $2 AND (r.uploaded_by = $1
               OR EXISTS (SELECT 1 FROM expenses e WHERE e.receipt_id = r.id AND ",
            visible!(),
            "))"
        ))
        .bind(person)
        .bind(id)
        .try_map(receipt)
        .fetch_optional(self.db())
        .await
        .map_err(failed("database.receipts.find.failed"))
    }

    async fn hold_receipt(&mut self, id: Uuid, person: Uuid) -> DomainResult<bool> {
        let held =
            sqlx::query("SELECT 1 FROM receipts WHERE id = $1 AND uploaded_by = $2 FOR KEY SHARE")
                .bind(id)
                .bind(person)
                .fetch_optional(self.db())
                .await
                .map_err(failed("database.receipts.hold.failed"))?;
        Ok(held.is_some())
    }

    async fn pending_receipts(&mut self, person: Uuid) -> DomainResult<PendingReceipts> {
        hold_counts(self.db(), person).await?;
        sqlx::query(
            "SELECT count(*) AS count, coalesce(sum(r.size), 0)::bigint AS size FROM receipts r
             WHERE r.uploaded_by = $1
               AND NOT EXISTS (SELECT 1 FROM expenses e WHERE e.receipt_id = r.id)",
        )
        .bind(person)
        .try_map(|row: PgRow| {
            Ok(PendingReceipts {
                count: row.unsigned("count")?,
                size: row.unsigned("size")?,
            })
        })
        .fetch_one(self.db())
        .await
        .map_err(failed("database.receipts.pending.failed"))
    }

    async fn stale_receipts(
        &mut self,
        cutoff: Timestamp,
        limit: u32,
    ) -> DomainResult<Vec<Receipt>> {
        sqlx::query(
            "SELECT * FROM receipts r WHERE r.created_at < $1
               AND NOT EXISTS (SELECT 1 FROM expenses e WHERE e.receipt_id = r.id)
             ORDER BY r.created_at LIMIT $2",
        )
        .bind(cutoff.to_sqlx())
        .bind(i64::from(limit))
        .try_map(receipt)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.receipts.stale.failed"))
    }

    // Locked before the check, which is a statement of its own: an expense that takes the receipt
    // meanwhile was either saved, and the check sees it, or waits and finds the receipt gone.
    async fn delete_receipt(&mut self, id: Uuid) -> DomainResult<bool> {
        sqlx::query("SELECT 1 FROM receipts WHERE id = $1 FOR UPDATE")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.receipts.lock.failed"))?;
        let deleted = sqlx::query(
            "DELETE FROM receipts r WHERE r.id = $1
               AND NOT EXISTS (SELECT 1 FROM expenses e WHERE e.receipt_id = r.id)",
        )
        .bind(id)
        .execute(self.db())
        .await
        .map_err(failed("database.receipts.delete.failed"))?;
        Ok(deleted.rows_affected() == 1)
    }
}
