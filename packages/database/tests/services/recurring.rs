use fairshare_core::domains::activity::Kind;
use fairshare_core::domains::expense::{CATCH_UP, Expense, ExpenseInput, Recurrence};
use jiff::SignedDuration;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{TestResult, World, even, filter};

impl World {
    async fn series(
        &self,
        group: Option<Uuid>,
        people: &[Uuid],
        date: &str,
        every: &str,
    ) -> Expense {
        let input = ExpenseInput {
            date: date.to_owned(),
            recurrence: every.to_owned(),
            ..even(group, people[0], people)
        };
        self.expenses
            .create(people[0], input)
            .await
            .expect("series")
    }

    /// Runs the job until nothing is due, and returns how many expenses it booked.
    async fn catch_up(&self) -> usize {
        let mut copies = 0;
        loop {
            let pass = self.expenses.run_recurring().await.expect("pass");
            assert!(pass.skipped.is_empty(), "{:?}", pass.skipped);
            copies += pass.copies;
            if pass.series == 0 {
                return copies;
            }
        }
    }

    async fn dates(&self, person: Uuid) -> Vec<String> {
        let page = self.expenses.list(&filter(person)).await.expect("list");
        page.items
            .iter()
            .map(|expense| expense.date.to_string())
            .collect()
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn the_schedule_moves_to_the_newest_copy(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    world
        .series(Some(flat), &[ada, ben], "2025-12-31", "monthly")
        .await;
    assert_eq!(world.catch_up().await, 2);
    assert_eq!(
        world.dates(ben).await,
        ["2026-02-28", "2026-01-31", "2025-12-31"]
    );
    let list = world.expenses.list(&filter(ada)).await?.items;
    let next: Vec<_> = list
        .iter()
        .filter_map(|expense| expense.next_date)
        .collect();
    assert_eq!(next, [jiff::civil::date(2026, 3, 31)]);
    assert_eq!(list[0].recurrence, Recurrence::Monthly);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn servers_book_each_date_once(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    for _ in 0..5 {
        world
            .series(Some(flat), &[ada, ben], "2026-03-01", "weekly")
            .await;
    }
    tokio::join!(world.catch_up(), world.catch_up(), world.catch_up());
    world.catch_up().await;
    assert_eq!(world.dates(ada).await.len(), 5 * 3);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_long_pause_books_a_few(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    world
        .series(Some(flat), &[ada, ben], "2025-03-20", "weekly")
        .await;
    assert_eq!(world.catch_up().await, CATCH_UP);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_series_ends_with_its_people(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let cy = world.sign_in("Cy").await;
    world.friends.add(ada, "cy@example.com", "").await?;
    world
        .series(Some(flat), &[ada, ben], "2026-03-10", "monthly")
        .await;
    world
        .series(None, &[ada, cy], "2026-03-10", "monthly")
        .await;
    world.pay(ben, ada, Some(flat)).await?;
    world.pay(cy, ada, None).await?;
    world.groups.remove_member(ada, flat, ben).await?;
    world.friends.remove(ada, cy).await?;
    world.clock.advance(SignedDuration::from_hours(24 * 40));
    assert_eq!(world.catch_up().await, 0);
    let stopped = world.feed(ada).await;
    let stopped = stopped.iter().filter(|kind| **kind == Kind::ExpenseStopped);
    assert_eq!(stopped.count(), 2);
    let list = world.expenses.list(&filter(ada)).await?.items;
    assert!(list.iter().all(|expense| expense.next_date.is_none()));
    Ok(())
}
