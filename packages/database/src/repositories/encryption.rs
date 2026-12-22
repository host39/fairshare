use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::encryption::EncryptionRepository;
use uuid::Uuid;

use crate::repositories::row::failed;
use crate::repositories::session::SqlxSession;

/// The ids of the groups `$1` belongs to.
macro_rules! mine {
    () => {
        "SELECT group_id FROM group_members WHERE person_id = $1 AND left_at IS NULL"
    };
}

/// Restricts `expenses e` to those outside groups that `$1` takes part in.
macro_rules! direct {
    () => {
        "e.group_id IS NULL AND EXISTS (SELECT 1 FROM expense_shares s
           WHERE s.expense_id = e.id AND s.person_id = $1)"
    };
}

/// Whether somebody else with an account takes part in `expenses e`.
macro_rules! shared {
    () => {
        "EXISTS (SELECT 1 FROM expense_shares s JOIN people p ON p.id = s.person_id
           WHERE s.expense_id = e.id AND p.id <> $1 AND p.account_id IS NOT NULL)"
    };
}

impl SqlxSession {
    async fn each(&mut self, person: Uuid, statements: &[&'static str]) -> DomainResult<()> {
        for statement in statements {
            sqlx::query(*statement)
                .bind(person)
                .execute(self.db())
                .await
                .map_err(failed("database.encryption.ledger.failed"))?;
        }
        Ok(())
    }
}

#[async_trait]
impl EncryptionRepository for SqlxSession {
    // Groups before expenses before people, like every other change. An insert that names the
    // person waits for the last lock.
    async fn lock_ledger(&mut self, person: Uuid) -> DomainResult<()> {
        self.each(
            person,
            &[
                concat!(
                    "SELECT 1 FROM groups WHERE id IN (",
                    mine!(),
                    ") ORDER BY id FOR UPDATE"
                ),
                concat!(
                    "SELECT 1 FROM expenses e WHERE ",
                    direct!(),
                    " ORDER BY id FOR UPDATE"
                ),
                "SELECT 1 FROM people WHERE id = $1 FOR UPDATE",
            ],
        )
        .await
    }

    async fn fingerprint(&mut self, person: Uuid) -> DomainResult<String> {
        sqlx::query_scalar(concat!(
            "SELECT encode(sha256(convert_to(coalesce(string_agg(line, E'\\n' ORDER BY line), ''),
               'UTF8')), 'hex')
             FROM (
               SELECT concat_ws(' ', 'group', id, updated_at) AS line FROM groups
                 WHERE id IN (",
            mine!(),
            ")
               UNION ALL
               SELECT concat_ws(' ', 'member', group_id, person_id, left_at) FROM group_members
                 WHERE group_id IN (",
            mine!(),
            ")
               UNION ALL
               SELECT concat_ws(' ', 'expense', id, updated_at, deleted_at, recurrence, next_date)
                 FROM expenses e WHERE e.group_id IN (",
            mine!(),
            ") OR (",
            direct!(),
            ")
               UNION ALL
               SELECT concat_ws(' ', 'comment', c.id) FROM comments c
                 JOIN expenses e ON e.id = c.expense_id
                 WHERE e.group_id IN (",
            mine!(),
            ") OR (",
            direct!(),
            ")
               UNION ALL
               SELECT concat_ws(' ', 'category', id, updated_at, deleted_at) FROM categories
                 WHERE owner_id = $1
               UNION ALL
               SELECT concat_ws(' ', 'friend', person_a, person_b) FROM friendships
                 WHERE person_a = $1 OR person_b = $1
             ) AS lines"
        ))
        .bind(person)
        .fetch_one(self.db())
        .await
        .map_err(failed("database.encryption.fingerprint.failed"))
    }

    async fn companions(&mut self, person: Uuid) -> DomainResult<Vec<Uuid>> {
        sqlx::query_scalar(concat!(
            "SELECT DISTINCT p.id FROM group_members m JOIN people p ON p.id = m.person_id
             WHERE m.left_at IS NULL AND p.id <> $1 AND p.account_id IS NOT NULL
               AND m.group_id IN (",
            mine!(),
            ")"
        ))
        .bind(person)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.encryption.companions.failed"))
    }

    async fn erase_ledger(&mut self, person: Uuid) -> DomainResult<()> {
        // People only `person` knows, found while something still leads to them.
        let strangers: Vec<Uuid> = sqlx::query_scalar(concat!(
            "SELECT id FROM people p WHERE p.account_id IS NULL AND (
               p.created_by = $1
               OR EXISTS (SELECT 1 FROM friendships f
                 WHERE (f.person_a = $1 AND f.person_b = p.id)
                   OR (f.person_b = $1 AND f.person_a = p.id))
               OR EXISTS (SELECT 1 FROM group_members m
                 WHERE m.person_id = p.id AND m.group_id IN (",
            mine!(),
            "))
               OR EXISTS (SELECT 1 FROM expense_shares o JOIN expenses e ON e.id = o.expense_id
                 WHERE o.person_id = p.id AND ",
            direct!(),
            "))"
        ))
        .bind(person)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.encryption.strangers.failed"))?;
        self.each(
            person,
            &[
                concat!("DELETE FROM groups WHERE id IN (", mine!(), ")"),
                concat!(
                    "DELETE FROM expenses e WHERE ",
                    direct!(),
                    " AND NOT ",
                    shared!()
                ),
                "DELETE FROM friendships WHERE person_a = $1 OR person_b = $1",
                "DELETE FROM reminders WHERE from_id = $1 OR to_id = $1",
                "DELETE FROM categories WHERE owner_id = $1",
                "DELETE FROM activities a WHERE a.actor_id = $1 AND a.group_id IS NULL
                   AND a.expense_id IS NULL AND NOT EXISTS (SELECT 1 FROM people p
                     WHERE p.id = ANY(a.involved) AND p.id <> $1 AND p.account_id IS NOT NULL)",
            ],
        )
        .await?;
        sqlx::query(
            "DELETE FROM people p WHERE p.id = ANY($1)
               AND NOT EXISTS (SELECT 1 FROM expense_shares WHERE person_id = p.id)
               AND NOT EXISTS (SELECT 1 FROM expenses
                 WHERE created_by = p.id OR updated_by = p.id)
               AND NOT EXISTS (SELECT 1 FROM comments WHERE person_id = p.id)
               AND NOT EXISTS (SELECT 1 FROM group_members WHERE person_id = p.id)
               AND NOT EXISTS (SELECT 1 FROM groups WHERE created_by = p.id)
               AND NOT EXISTS (SELECT 1 FROM friendships WHERE person_a = p.id OR person_b = p.id)
               AND NOT EXISTS (SELECT 1 FROM reminders WHERE from_id = p.id OR to_id = p.id)
               AND NOT EXISTS (SELECT 1 FROM activities WHERE actor_id = p.id)
               AND NOT EXISTS (SELECT 1 FROM people WHERE created_by = p.id)",
        )
        .bind(strangers)
        .execute(self.db())
        .await
        .map_err(failed("database.encryption.people.failed"))?;
        Ok(())
    }

    async fn set_encrypted(&mut self, person: Uuid, is_encrypted: bool) -> DomainResult<()> {
        sqlx::query("UPDATE people SET is_encrypted = $2 WHERE id = $1")
            .bind(person)
            .bind(is_encrypted)
            .execute(self.db())
            .await
            .map_err(failed("database.encryption.switch.failed"))?;
        Ok(())
    }
}
