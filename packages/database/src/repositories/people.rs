use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::person::{Notifications, Person, PersonRepository, Switches};
use jiff_sqlx::ToSqlx;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use sqlx::postgres::{PgConnection, PgRow};
use sqlx::types::Json;
use uuid::Uuid;

use crate::repositories::row::{Columns, failed};
use crate::repositories::session::SqlxSession;

/// [`Notifications`] as the `notifications` column has them.
#[derive(Deserialize, Serialize)]
struct SavedNotifications {
    email: SavedSwitches,
    push: SavedSwitches,
}

#[derive(Deserialize, Serialize)]
struct SavedSwitches {
    expense_added: bool,
    expense_updated: bool,
    payment_received: bool,
    added_to_group: bool,
    reminders: bool,
    approvals: bool,
}

impl From<Switches> for SavedSwitches {
    fn from(switches: Switches) -> Self {
        Self {
            expense_added: switches.expense_added,
            expense_updated: switches.expense_updated,
            payment_received: switches.payment_received,
            added_to_group: switches.added_to_group,
            reminders: switches.reminders,
            approvals: switches.approvals,
        }
    }
}

impl From<SavedSwitches> for Switches {
    fn from(switches: SavedSwitches) -> Self {
        Self {
            expense_added: switches.expense_added,
            expense_updated: switches.expense_updated,
            payment_received: switches.payment_received,
            added_to_group: switches.added_to_group,
            reminders: switches.reminders,
            approvals: switches.approvals,
        }
    }
}

fn saved(notifications: Notifications) -> Json<SavedNotifications> {
    Json(SavedNotifications {
        email: notifications.email.into(),
        push: notifications.push.into(),
    })
}

fn person(row: PgRow) -> sqlx::Result<Person> {
    let notifications: SavedNotifications = row.json("notifications")?;
    Ok(Person {
        id: row.try_get("id")?,
        account_id: row.try_get("account_id")?,
        email: row.try_get("email")?,
        name: row.try_get("name")?,
        default_currency: row.currency("default_currency")?,
        avatar_color: row.try_get("avatar_color")?,
        gravatar: row.try_get("gravatar")?,
        is_encrypted: row.try_get("is_encrypted")?,
        timezone: row.try_get("timezone")?,
        notifications: Notifications {
            email: notifications.email.into(),
            push: notifications.push.into(),
        },
        created_by: row.try_get("created_by")?,
        created_at: row.time("created_at")?,
        updated_at: row.time("updated_at")?,
    })
}

/// Makes others who count something of `person` wait until the transaction ends.
pub(crate) async fn hold_counts(db: &mut PgConnection, person: Uuid) -> DomainResult<()> {
    sqlx::query("SELECT 1 FROM people WHERE id = $1 FOR NO KEY UPDATE")
        .bind(person)
        .execute(db)
        .await
        .map_err(failed("database.people.hold.failed"))?;
    Ok(())
}

#[async_trait]
impl PersonRepository for SqlxSession {
    async fn person(&mut self, id: Uuid) -> DomainResult<Option<Person>> {
        sqlx::query("SELECT * FROM people WHERE id = $1")
            .bind(id)
            .try_map(person)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.people.find.failed"))
    }

    async fn person_by_account(&mut self, account: Uuid) -> DomainResult<Option<Person>> {
        sqlx::query("SELECT * FROM people WHERE account_id = $1")
            .bind(account)
            .try_map(person)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.people.find-account.failed"))
    }

    async fn person_by_email(&mut self, email: &str) -> DomainResult<Option<Person>> {
        sqlx::query("SELECT * FROM people WHERE email = $1")
            .bind(email)
            .try_map(person)
            .fetch_optional(self.db())
            .await
            .map_err(failed("database.people.find-email.failed"))
    }

    async fn people(&mut self, ids: &[Uuid]) -> DomainResult<Vec<Person>> {
        sqlx::query("SELECT * FROM people WHERE id = ANY($1) ORDER BY lower(name), id")
            .bind(ids)
            .try_map(person)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.people.list.failed"))
    }

    async fn people_by_account(&mut self, accounts: &[Uuid]) -> DomainResult<Vec<Person>> {
        sqlx::query("SELECT * FROM people WHERE account_id = ANY($1) ORDER BY lower(name), id")
            .bind(accounts)
            .try_map(person)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.people.list-accounts.failed"))
    }

    async fn accounts(&mut self) -> DomainResult<Vec<Uuid>> {
        sqlx::query_scalar("SELECT account_id FROM people WHERE account_id IS NOT NULL")
            .fetch_all(self.db())
            .await
            .map_err(failed("database.people.accounts.failed"))
    }

    async fn insert_person(&mut self, person: &Person) -> DomainResult<bool> {
        let inserted = sqlx::query(
            "INSERT INTO people (created_at, updated_at, id, account_id, created_by, gravatar,
               is_encrypted, email, name, default_currency, avatar_color, timezone, notifications)
             VALUES ($1, $2, $3, $4, $5, $6, false, $7, $8, $9, $10, $11, $12) ON CONFLICT DO NOTHING",
        )
        .bind(person.created_at.to_sqlx())
        .bind(person.updated_at.to_sqlx())
        .bind(person.id)
        .bind(person.account_id)
        .bind(person.created_by)
        .bind(person.gravatar)
        .bind(&person.email)
        .bind(&person.name)
        .bind(person.default_currency)
        .bind(&person.avatar_color)
        .bind(&person.timezone)
        .bind(saved(person.notifications))
        .execute(self.db())
        .await
        .map_err(failed("database.people.insert.failed"))?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn update_person(&mut self, person: &Person) -> DomainResult<()> {
        sqlx::query(
            "UPDATE people SET updated_at = $2, account_id = $3, created_by = $4, gravatar = $5,
               email = $6, name = $7, default_currency = $8, avatar_color = $9, timezone = $10,
               notifications = $11
             WHERE id = $1",
        )
        .bind(person.id)
        .bind(person.updated_at.to_sqlx())
        .bind(person.account_id)
        .bind(person.created_by)
        .bind(person.gravatar)
        .bind(&person.email)
        .bind(&person.name)
        .bind(person.default_currency)
        .bind(&person.avatar_color)
        .bind(&person.timezone)
        .bind(saved(person.notifications))
        .execute(self.db())
        .await
        .map_err(failed("database.people.update.failed"))?;
        Ok(())
    }

    async fn placeholders(&mut self, creator: Uuid) -> DomainResult<u32> {
        hold_counts(self.db(), creator).await?;
        sqlx::query(
            "SELECT count(*) AS count FROM people
             WHERE created_by = $1 AND account_id IS NULL AND email IS NULL",
        )
        .bind(creator)
        .try_map(|row: PgRow| row.unsigned("count"))
        .fetch_one(self.db())
        .await
        .map_err(failed("database.people.placeholders.failed"))
    }
}
