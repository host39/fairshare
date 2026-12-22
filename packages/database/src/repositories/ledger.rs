use std::collections::HashMap;

use async_trait::async_trait;
use fairshare_core::DomainResult;
use fairshare_core::domains::balance::{Entry, GroupRef, LedgerRepository, Position};
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

use crate::repositories::row::failed;
use crate::repositories::session::SqlxSession;

/// One share, with the expense it belongs to.
struct Line {
    expense: Uuid,
    group: Option<Uuid>,
    currency: String,
    position: Position,
}

macro_rules! select {
    ($condition:literal) => {
        concat!(
            "SELECT e.id, e.group_id, e.currency, s.person_id, s.paid, s.owed
             FROM expenses e JOIN expense_shares s ON s.expense_id = e.id
             WHERE e.deleted_at IS NULL AND ",
            $condition,
            " ORDER BY e.id, s.person_id"
        )
    };
}

fn line(row: PgRow) -> sqlx::Result<Line> {
    Ok(Line {
        expense: row.try_get("id")?,
        group: row.try_get("group_id")?,
        currency: row.try_get("currency")?,
        position: Position {
            person: row.try_get("person_id")?,
            paid: row.try_get("paid")?,
            owed: row.try_get("owed")?,
        },
    })
}

/// Joins the lines of each expense, which follow each other, into entries with their group.
fn entries(lines: Vec<Line>) -> Vec<(Option<Uuid>, Entry)> {
    let mut entries: Vec<(Option<Uuid>, Entry)> = Vec::new();
    let mut last = None;
    for line in lines {
        if last != Some(line.expense) {
            last = Some(line.expense);
            entries.push((
                line.group,
                Entry {
                    currency: line.currency,
                    shares: Vec::new(),
                },
            ));
        }
        if let Some((_, entry)) = entries.last_mut() {
            entry.shares.push(line.position);
        }
    }
    entries
}

#[async_trait]
impl LedgerRepository for SqlxSession {
    async fn ledger_groups(&mut self, person: Uuid) -> DomainResult<Vec<GroupRef>> {
        sqlx::query(
            "SELECT g.id, g.name, g.simplify_debts FROM groups g
             JOIN group_members m ON m.group_id = g.id
             WHERE m.person_id = $1 AND m.left_at IS NULL",
        )
        .bind(person)
        .try_map(|row: PgRow| {
            Ok(GroupRef {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                simplify: row.try_get("simplify_debts")?,
            })
        })
        .fetch_all(self.db())
        .await
        .map_err(failed("database.ledger.groups.failed"))
    }

    async fn group_entries(&mut self, groups: &[Uuid]) -> DomainResult<HashMap<Uuid, Vec<Entry>>> {
        let lines = sqlx::query(select!("e.group_id = ANY($1)"))
            .bind(groups)
            .try_map(line)
            .fetch_all(self.db())
            .await
            .map_err(failed("database.ledger.group-entries.failed"))?;
        let mut by_group = HashMap::<Uuid, Vec<Entry>>::new();
        for (group, entry) in entries(lines) {
            if let Some(group) = group {
                by_group.entry(group).or_default().push(entry);
            }
        }
        Ok(by_group)
    }

    async fn direct_entries(&mut self, person: Uuid) -> DomainResult<Vec<Entry>> {
        let lines = sqlx::query(select!(
            "e.group_id IS NULL AND EXISTS (SELECT 1 FROM expense_shares mine
               WHERE mine.expense_id = e.id AND mine.person_id = $1)"
        ))
        .bind(person)
        .try_map(line)
        .fetch_all(self.db())
        .await
        .map_err(failed("database.ledger.direct-entries.failed"))?;
        Ok(entries(lines).into_iter().map(|(_, entry)| entry).collect())
    }
}
