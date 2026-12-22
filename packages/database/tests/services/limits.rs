use fairshare_core::domains::group::NewGroup;
use fairshare_core::domains::invite::MAX_ACTIVE;
use fairshare_core::domains::person::{MAX_INVITES, MAX_PLACEHOLDERS};
use jiff::SignedDuration;
use sqlx::PgPool;

use crate::support::{ALL, LIMITED, TestResult, World, code, named};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn quotas_hold_under_load(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let hour = SignedDuration::from_hours(1);
    let take = async || {
        let mut work = world.runtime.begin().await?;
        let now = work.now;
        let taken = work.db.take("test", 3, hour, now).await?;
        work.commit().await?;
        Ok::<_, fairshare_core::DomainError>(taken)
    };
    let taken = futures_util::future::try_join_all((0..8).map(|_| take())).await?;
    assert_eq!(taken.iter().filter(|taken| **taken).count(), 3);
    world.clock.advance(hour);
    assert!(take().await?);

    let mut work = world.runtime.begin().await?;
    assert!(!work.db.take("none", 0, hour, work.now).await?);
    let later = work.now + hour;
    work.db.purge_quotas(later).await?;
    work.commit().await?;
    assert_eq!(world.count("SELECT count(*) FROM quotas").await, 0);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn invitations_are_limited(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    for index in 0..MAX_INVITES {
        let email = format!("guest{index}@example.com");
        world.friends.add(ada, &email, "").await?;
    }
    assert_eq!(
        code(&world.friends.add(ada, "more@example.com", "").await),
        LIMITED
    );
    assert_eq!(world.outbox.take().len(), MAX_INVITES as usize);
    assert_eq!(
        world.friends.list(ada, ALL).await?.total,
        u64::from(MAX_INVITES)
    );
    world.friends.add(ada, "", "Sam").await?;
    world.clock.advance(SignedDuration::from_hours(25));
    world.friends.add(ada, "more@example.com", "").await?;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn counted_things_stop_at_their_limit(pool: PgPool) -> TestResult {
    let (world, ada, _, flat) = World::flat(pool).await;
    let links = (0..MAX_ACTIVE + 4).map(|_| world.invites.create(ada, flat));
    let links = futures_util::future::join_all(links).await;
    assert_eq!(links.iter().filter(|link| link.is_ok()).count(), MAX_ACTIVE);

    sqlx::query(
        "INSERT INTO people (created_at, updated_at, id, created_by, gravatar, is_encrypted, name,
           default_currency, avatar_color, timezone, notifications)
         SELECT now(), now(), gen_random_uuid(), $1, false, false, 'Sam', 'USD', '#000000',
           'UTC', notifications
         FROM people, generate_series(2, $2) WHERE id = $1",
    )
    .bind(ada)
    .bind(i64::from(MAX_PLACEHOLDERS))
    .execute(&world.pool)
    .await?;
    let (first, second) = tokio::join!(
        world.friends.add(ada, "", "Last"),
        world.friends.add(ada, "", "Late")
    );
    assert_ne!(first.is_ok(), second.is_ok());
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn nobody_joins_too_many_groups(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    sqlx::raw_sql(
        "INSERT INTO groups (created_at, updated_at, id, created_by, simplify_debts, name, kind,
           default_currency, emoji, color)
         SELECT now(), now(), gen_random_uuid(), id, true, 'Trip', 'trip', 'USD', '', '#000000'
         FROM people, generate_series(2, 1000);
         INSERT INTO group_members (joined_at, group_id, person_id)
         SELECT now(), id, created_by FROM groups",
    )
    .execute(&world.pool)
    .await?;
    let input = NewGroup {
        patch: named("Last"),
        ..NewGroup::default()
    };
    let (first, second) = tokio::join!(
        world.groups.create(ada, input.clone()),
        world.groups.create(ada, input.clone())
    );
    assert_ne!(first.is_ok(), second.is_ok());
    Ok(())
}
