use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::push::{Device, PushRepository, Saved};
use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::people::hold_counts;
use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

fn device(row: PgRow) -> sqlx::Result<Device> {
    Ok(Device {
        id: row.try_get("id")?,
        person: row.try_get("person_id")?,
        session: row.try_get("session_id")?,
        endpoint: row.try_get("endpoint")?,
        key: row.try_get("key")?,
        secret: row.try_get("secret")?,
        platform: row.parsed("platform")?,
        label: row.try_get("label")?,
        created_at: row.time("created_at")?,
        last_success_at: row.maybe_time("last_success_at")?,
        failures: row.unsigned("failures")?,
    })
}

#[async_trait]
impl PushRepository for SqlxSession {
    async fn save_device(&mut self, device: &Device, limit: usize) -> DomainResult<Saved> {
        hold_counts(self.db(), device.person).await?;
        // Held, so that the session cannot end before the device is saved.
        let session = sqlx::query("SELECT 1 FROM auth.sessions WHERE id = $1 FOR KEY SHARE")
            .bind(device.session)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.push.hold-session.failed"))?;
        if session.is_none() {
            return Ok(Saved::SignedOut);
        }
        let others: usize = sqlx::query(
            "SELECT count(*) AS count FROM push_devices WHERE person_id = $1 AND endpoint <> $2",
        )
        .bind(device.person)
        .bind(&device.endpoint)
        .try_map(|row: PgRow| row.unsigned("count"))
        .fetch_one(self.db())
        .await
        .map_err(failed("database.push.count.failed"))?;
        if others >= limit {
            return Ok(Saved::Full);
        }
        // Only a row this statement inserted has no `xmax`.
        sqlx::query(
            "INSERT INTO push_devices AS known (created_at, failures, id, person_id, session_id,
               platform, endpoint, key, secret, label)
             VALUES ($1, 0, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (endpoint) DO UPDATE SET person_id = EXCLUDED.person_id,
               session_id = EXCLUDED.session_id, platform = EXCLUDED.platform, key = EXCLUDED.key,
               secret = EXCLUDED.secret, label = EXCLUDED.label,
               failures = CASE WHEN known.key = EXCLUDED.key AND known.secret = EXCLUDED.secret
                 THEN known.failures ELSE 0 END
             RETURNING *, xmax = 0 AS created",
        )
        .bind(device.created_at.to_sqlx())
        .bind(device.id)
        .bind(device.person)
        .bind(device.session)
        .bind(device.platform.as_str())
        .bind(&device.endpoint)
        .bind(&device.key)
        .bind(&device.secret)
        .bind(&device.label)
        .try_map(|row: PgRow| {
            let created: bool = row.try_get("created")?;
            let device = self::device(row)?;
            Ok(if created {
                Saved::New(device)
            } else {
                Saved::Known(device)
            })
        })
        .fetch_one(self.db())
        .await
        .map_err(failed("database.push.save.failed"))
    }

    async fn devices(&mut self, person: Uuid) -> DomainResult<Vec<Device>> {
        sqlx::query("SELECT * FROM push_devices WHERE person_id = $1 ORDER BY created_at DESC, id")
            .bind(person)
            .try_map(device)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.push.list.failed"))
    }

    async fn delete_device(&mut self, person: Uuid, id: Uuid) -> DomainResult<bool> {
        let deleted = sqlx::query("DELETE FROM push_devices WHERE id = $1 AND person_id = $2")
            .bind(id)
            .bind(person)
            .execute(self.db())
            .await
            .map_err(failed("database.push.delete.failed"))?;
        Ok(deleted.rows_affected() == 1)
    }

    async fn device_worked(&mut self, id: Uuid, now: Timestamp) -> DomainResult<()> {
        sqlx::query("UPDATE push_devices SET last_success_at = $2, failures = 0 WHERE id = $1")
            .bind(id)
            .bind(now.to_sqlx())
            .execute(self.db())
            .await
            .map_err(failed("database.push.worked.failed"))?;
        Ok(())
    }

    async fn device_failed(&mut self, id: Uuid, limit: u32) -> DomainResult<bool> {
        sqlx::query("UPDATE push_devices SET failures = failures + 1 WHERE id = $1")
            .bind(id)
            .execute(self.db())
            .await
            .map_err(failed("database.push.failed.failed"))?;
        let removed = sqlx::query("DELETE FROM push_devices WHERE id = $1 AND failures >= $2")
            .bind(id)
            .bind(i64::from(limit))
            .execute(self.db())
            .await
            .map_err(failed("database.push.give-up.failed"))?;
        Ok(removed.rows_affected() == 1)
    }
}
