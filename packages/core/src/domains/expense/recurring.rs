use uuid::Uuid;

use crate::domains::activity::{self, Data};
use crate::domains::expense::access;
use crate::domains::expense::model::Expense;
use crate::domains::expense::recurrence::Recurrence;
use crate::domains::expense::repository::Due;
use crate::domains::expense::service::{ExpenseService, record};
use crate::ports::store::Work;
use crate::shared::errors::{DomainError, DomainResult};

/// How many due series one pass takes on.
const BATCH: u32 = 100;

/// What one pass over the due series did.
#[derive(Debug, Default)]
pub struct RecurringPass {
    /// Series that repeated or ended. While there are some, more may be due.
    pub series: usize,
    /// Expenses booked.
    pub copies: usize,
    /// Series that failed. They stay due and never hold up the others.
    pub skipped: Vec<(Uuid, DomainError)>,
}

impl ExpenseService {
    /// Books the due copies of recurring expenses. The schedule moves to the newest copy, so
    /// editing the latest expense edits the series.
    pub async fn run_recurring(&self) -> DomainResult<RecurringPass> {
        let mut work = self.runtime.begin().await?;
        let today = work.today();
        let due = work.db.due_expenses(today, BATCH).await?;
        drop(work);
        let mut pass = RecurringPass::default();
        for series in due {
            match self.repeat(series).await {
                Ok(Some(copies)) => {
                    pass.series += 1;
                    pass.copies += copies;
                }
                Ok(None) => {}
                Err(error) => pass.skipped.push((series.id, error)),
            }
        }
        Ok(pass)
    }

    /// Books the missed dates of one series, and returns how many. `None` when another server is
    /// at it, or the group is gone.
    async fn repeat(&self, due: Due) -> DomainResult<Option<usize>> {
        let mut work = self.runtime.begin().await?;
        let today = work.today();
        let group = match due.group {
            Some(id) => match work.db.hold_group(id).await? {
                Some(group) => Some(group),
                None => return Ok(None),
            },
            None => None,
        };
        // Read again under its lock, so each date is booked once and an edit saved meanwhile
        // counts.
        let Some(source) = work.db.claim_due(due.id, today).await? else {
            return Ok(None);
        };
        work.db.end_series(source.id, work.now).await?;
        let allowed = match &group {
            Some(group) => access::all_members(group, &source.shares),
            None => still_connected(&mut work, &source).await?,
        };
        let actor = source.created_by;
        if !allowed {
            // A copy never bills someone who left the group or is no longer connected.
            let kind = activity::Kind::ExpenseStopped;
            record(&mut work, actor, kind, &source, group.as_ref(), Data::new()).await?;
            work.commit().await?;
            return Ok(Some(0));
        }
        let anchor = source.anchor_day.unwrap_or_else(|| source.date.day());
        let next = source.next_date.unwrap_or(source.date);
        let (dates, next) = source.recurrence.missed(next, today, anchor);
        for (index, date) in dates.iter().enumerate() {
            let last = index + 1 == dates.len();
            let copy = Expense {
                id: Uuid::new_v4(),
                date: *date,
                receipt: None,
                recurrence: if last {
                    source.recurrence
                } else {
                    Recurrence::None
                },
                next_date: last.then_some(next),
                anchor_day: last.then_some(anchor),
                created_at: work.now,
                updated_at: work.now,
                comments: 0,
                ..source.clone()
            };
            work.db.insert_expense(&copy).await?;
            let extra = Data::from_iter([("recurring".to_owned(), true.into())]);
            let kind = activity::Kind::ExpenseCreated;
            record(&mut work, actor, kind, &copy, group.as_ref(), extra).await?;
        }
        work.commit().await?;
        Ok(Some(dates.len()))
    }
}

async fn still_connected(work: &mut Work, expense: &Expense) -> DomainResult<bool> {
    Ok(
        access::connected(work, expense.created_by, &expense.shares).await?
            && access::linked(work, &expense.shares).await?,
    )
}
