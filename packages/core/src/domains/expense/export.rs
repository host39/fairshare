use std::collections::HashSet;

use jiff::civil::Date;
use uuid::Uuid;

use crate::domains::expense::model::{Expense, Kind};
use crate::domains::expense::service::ExpenseService;
use crate::domains::group;
use crate::domains::person::Person;
use crate::ports::store::Work;
use crate::shared::errors::DomainResult;

/// How many expenses are read at a time, so a large group is never held in memory.
const PAGE: u32 = 200;

/// The head of a group's export.
#[derive(Clone, Debug)]
pub struct ExportTable {
    pub name: String,
    /// Who gets a column: the members by name, then people who left but are in an expense, by
    /// name, so two exports of the same group are the same file.
    pub people: Vec<Person>,
}

/// One expense, with what each person of the table paid minus what they owe.
#[derive(Clone, Debug)]
pub struct ExportRow {
    pub date: Date,
    pub description: String,
    pub category: String,
    pub kind: Kind,
    pub currency: &'static str,
    pub total: i64,
    pub nets: Vec<i64>,
}

impl ExpenseService {
    /// Reads a group for a spreadsheet, the oldest expense first. `write` turns the head and the
    /// rows into the file, a page at a time. Everything is read as it was at one moment.
    pub async fn export<T: Default + Send>(
        &self,
        actor: Uuid,
        group: Uuid,
        head: impl Fn(&mut T, &ExportTable) + Send,
        row: impl Fn(&mut T, &ExportRow) + Send,
    ) -> DomainResult<(String, T)> {
        let mut work = self.runtime.snapshot().await?;
        let group = group::member(&mut work, actor, group).await?;
        let mut people = work.db.people(&group.members).await?;
        let mut left = HashSet::new();
        let mut last = None;
        while let Some(page) = next_page(&mut work, group.id, &mut last).await? {
            left.extend(page.iter().flat_map(Expense::people));
        }
        let former: Vec<Uuid> = left.into_iter().filter(|id| !group.has(*id)).collect();
        people.extend(work.db.people(&former).await?);
        let table = ExportTable {
            name: group.name,
            people,
        };
        let mut file = T::default();
        head(&mut file, &table);
        let mut last = None;
        while let Some(page) = next_page(&mut work, group.id, &mut last).await? {
            for expense in page {
                let nets = table.people.iter().map(|person| expense.net(person.id));
                let line = ExportRow {
                    nets: nets.collect(),
                    date: expense.date,
                    kind: expense.kind,
                    currency: expense.currency,
                    total: expense.total,
                    description: expense.description,
                    category: expense.category,
                };
                row(&mut file, &line);
            }
        }
        Ok((table.name, file))
    }
}

/// The page after `last`, which it moves on. `None` at the end.
async fn next_page(
    work: &mut Work,
    group: Uuid,
    last: &mut Option<Expense>,
) -> DomainResult<Option<Vec<Expense>>> {
    let page = work.db.expenses_after(group, last.as_ref(), PAGE).await?;
    match page.last() {
        Some(expense) => {
            *last = Some(expense.clone());
            Ok(Some(page))
        }
        None => Ok(None),
    }
}
