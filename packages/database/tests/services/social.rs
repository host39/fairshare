use fairshare_core::domains::activity::Kind;
use fairshare_core::domains::person::{NotificationsPatch, PersonPatch, SwitchesPatch};
use jiff::SignedDuration;
use sqlx::PgPool;

use crate::support::{ALL, CONFLICT, LIMITED, NOT_FOUND, TestResult, World, code, even};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn friends_stay_until_they_are_settled(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    let cy = world.sign_in("Cy").await;
    assert_eq!(code(&world.friends.get(ada, cy).await), NOT_FOUND);
    world.friends.add(ada, "Cy@Example.com", "").await?;
    world.shared(ada, cy, None).await;
    assert_eq!(world.balances.totals(ada).await?.owed.list().len(), 1);
    for (me, other) in [(ada, cy), (cy, ada)] {
        assert_eq!(code(&world.friends.remove(me, other).await), CONFLICT);
    }
    world.pay(cy, ada, None).await?;
    world.friends.remove(ada, cy).await?;
    assert_eq!(world.friends.list(ada, ALL).await?.total, 0);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn friendships_never_end_with_a_new_debt(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    let ben = world.sign_in("Ben").await;
    for _ in 0..10 {
        world.friends.add(ada, "ben@example.com", "").await?;
        let (booked, removed) = tokio::join!(
            world.expenses.create(ada, even(None, ada, &[ada, ben])),
            world.friends.remove(ada, ben)
        );
        assert_ne!(booked.is_ok(), removed.is_ok(), "{booked:?} {removed:?}");
        if let Ok(expense) = booked {
            world.expenses.delete(ada, expense.id).await?;
        }
    }
    Ok(())
}

/// Someone known by name gets an email address once, and becomes the account that proves it.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn invited_people_keep_their_expenses(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    let mal = world.sign_in("Mal").await;
    let sam = world.friends.add(ada, "", "Sam").await?.person.id;
    world.shared(ada, sam, None).await;
    assert_eq!(
        code(&world.friends.invite(mal, sam, "sam@example.com").await),
        NOT_FOUND
    );
    world.friends.invite(ada, sam, "sam@example.com").await?;
    assert_eq!(world.outbox.take().len(), 1);
    let again = world.friends.invite(ada, sam, "sam2@example.com").await;
    assert_eq!(code(&again), CONFLICT);

    assert_eq!(world.sign_in("Sam").await, sam);
    assert_eq!(
        world.balances.totals(sam).await?.owing.list()[0].amount,
        5000
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn reminders_are_rare(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let settled = world.reminders.send(ada, ben, Some(flat)).await;
    assert_eq!(code(&settled), CONFLICT);
    world.shared(ada, ben, Some(flat)).await;
    world.outbox.take();

    let (first, second) = tokio::join!(
        world.reminders.send(ada, ben, Some(flat)),
        world.reminders.send(ada, ben, Some(flat))
    );
    let mut answers = [code(&first), code(&second)];
    answers.sort();
    assert_eq!(answers, [LIMITED, "ok"]);
    assert_eq!(world.outbox.subjects("Ben").len(), 1);
    assert!(world.feed(ben).await.contains(&Kind::ReminderSent));
    world.reminders.send(ada, ben, None).await?;
    world.clock.advance(SignedDuration::from_hours(25));
    world.reminders.send(ada, ben, Some(flat)).await?;

    let sam = world.friends.add(ada, "", "Sam").await?.person.id;
    world.shared(ada, sam, None).await;
    assert_eq!(code(&world.reminders.send(ada, sam, None).await), CONFLICT);
    let mal = world.sign_in("Mal").await;
    assert_eq!(code(&world.reminders.send(mal, ada, None).await), NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn people_hear_what_they_want(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    world.shared(ada, ben, Some(flat)).await;
    let sent = world.outbox.take();
    assert_eq!(sent.len(), 1, "not to Ada, who added it");
    assert_eq!((sent[0].email.is_some(), sent[0].person), (true, Some(ben)));

    let off = SwitchesPatch {
        expense_added: Some(false),
        ..SwitchesPatch::default()
    };
    let patch = PersonPatch {
        gravatar: Some(true),
        notifications: Some(NotificationsPatch {
            email: off,
            push: off,
        }),
        ..PersonPatch::default()
    };
    world.people.update(ben, patch).await?;
    let ben_now = world.people.get(ben).await?;
    assert!(!ben_now.notifications.push.expense_added && ben_now.notifications.push.reminders);
    assert!(world.people.picture(&ben_now, 64).is_some());
    world.shared(ada, ben, Some(flat)).await;
    assert!(world.outbox.take().is_empty());
    Ok(())
}
