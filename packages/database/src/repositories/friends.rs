use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::friend::FriendRepository;
use uuid::Uuid;

use crate::repositories::row::failed;
use crate::repositories::session::SqlxSession;

/// A friendship is stored once, the lower id first.
fn ordered(a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    (a.min(b), a.max(b))
}

/// The name of the lock on the connection between two people.
fn lock(a: Uuid, b: Uuid) -> String {
    let (a, b) = ordered(a, b);
    format!("friendship:{a}:{b}")
}

#[async_trait]
impl FriendRepository for SqlxSession {
    async fn add_friend(&mut self, a: Uuid, b: Uuid) -> DomainResult<()> {
        let (a, b) = ordered(a, b);
        sqlx::query(
            "INSERT INTO friendships (person_a, person_b) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(a)
        .bind(b)
        .execute(self.db())
        .await
        .map_err(failed("database.friends.insert.failed"))?;
        Ok(())
    }

    async fn remove_friend(&mut self, a: Uuid, b: Uuid) -> DomainResult<bool> {
        let (a, b) = ordered(a, b);
        let removed = sqlx::query("DELETE FROM friendships WHERE person_a = $1 AND person_b = $2")
            .bind(a)
            .bind(b)
            .execute(self.db())
            .await
            .map_err(failed("database.friends.delete.failed"))?;
        Ok(removed.rows_affected() == 1)
    }

    async fn connections(&mut self, person: Uuid) -> DomainResult<Vec<Uuid>> {
        sqlx::query_scalar(
            "SELECT person_b FROM friendships WHERE person_a = $1
             UNION SELECT person_a FROM friendships WHERE person_b = $1
             UNION SELECT other.person_id FROM group_members mine
               JOIN group_members other ON other.group_id = mine.group_id AND other.left_at IS NULL
               WHERE mine.person_id = $1 AND mine.left_at IS NULL AND other.person_id <> $1",
        )
        .bind(person)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.friends.list.failed"))
    }

    async fn connected(&mut self, a: Uuid, b: Uuid) -> DomainResult<bool> {
        let (a, b) = ordered(a, b);
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM friendships WHERE person_a = $1 AND person_b = $2)
               OR EXISTS (SELECT 1 FROM group_members m1 JOIN group_members m2 USING (group_id)
                 WHERE m1.person_id = $1 AND m2.person_id = $2
                   AND m1.left_at IS NULL AND m2.left_at IS NULL)",
        )
        .bind(a)
        .bind(b)
        .fetch_one(self.db())
        .await
        .map_err(failed("database.friends.connected.failed"))
    }

    async fn lock_connection(&mut self, a: Uuid, b: Uuid) -> DomainResult<()> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(lock(a, b))
            .execute(self.db())
            .await
            .map_err(failed("database.friends.lock.failed"))?;
        Ok(())
    }

    async fn hold_connection(&mut self, a: Uuid, b: Uuid) -> DomainResult<()> {
        sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
            .bind(lock(a, b))
            .execute(self.db())
            .await
            .map_err(failed("database.friends.hold.failed"))?;
        Ok(())
    }
}
