use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::reminder::{Reminder, ReminderRepository};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;

use crate::repositories::row::failed;
use crate::repositories::session::SqlxSession;

#[async_trait]
impl ReminderRepository for SqlxSession {
    async fn claim_reminder(
        &mut self,
        reminder: &Reminder,
        since: Timestamp,
    ) -> DomainResult<bool> {
        let claimed = sqlx::query(
            "INSERT INTO reminders (sent_at, id, from_id, to_id, group_id)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT ON CONSTRAINT reminders_scope_key
             DO UPDATE SET id = EXCLUDED.id, sent_at = EXCLUDED.sent_at
             WHERE reminders.sent_at <= $6",
        )
        .bind(reminder.sent_at.to_sqlx())
        .bind(reminder.id)
        .bind(reminder.from)
        .bind(reminder.to)
        .bind(reminder.group)
        .bind(since.to_sqlx())
        .execute(self.db())
        .await
        .map_err(failed("database.reminders.claim.failed"))?;
        Ok(claimed.rows_affected() == 1)
    }
}
