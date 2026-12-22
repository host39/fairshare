use fairshare_core::domains::person::Status as PersonStatus;
use fairshare_core::domains::signup::{Admission, Mode, Policy, Staff, Status};
use jiff::SignedDuration;
use sqlx::PgPool;

use crate::support::{ALL, NOT_FOUND, TestResult, World, code};

const REFUSED: &str = "FORBIDDEN";

impl World {
    async fn boss(&self) -> Staff {
        let person = self.sign_in("Boss").await;
        sqlx::query("UPDATE auth.users SET role = 'administrator' WHERE username = 'Boss'")
            .execute(&self.pool)
            .await
            .expect("role");
        Staff {
            person,
            is_administrator: true,
            is_manager: false,
        }
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn invited_people_get_in(pool: PgPool) -> TestResult {
    let (world, ada, _, flat) = World::flat(pool).await;
    let stranger = world.account("Mal", true).await;
    assert_eq!(code(&world.signup.join(&stranger, None).await), REFUSED);
    let gone = "SELECT count(*) FROM auth.users WHERE username = 'Mal'";
    assert_eq!(world.count(gone).await, 0);

    let cy = world.friends.add(ada, "cy@example.com", "Cy").await?.person;
    assert_eq!(cy.status(), PersonStatus::Invited);
    let account = world.account("Cy", true).await;
    let Admission::Joined(person) = world.signup.join(&account, None).await? else {
        panic!("Cy was invited");
    };
    assert_eq!((person.id, person.status()), (cy.id, PersonStatus::Active));

    let link = world.invites.create(ada, flat).await?.token;
    let account = world.account("Dan", true).await;
    let joined = world.signup.join(&account, Some(&link)).await?;
    assert!(matches!(joined, Admission::Joined(_)));
    let waiting = "SELECT count(*) FROM auth.users WHERE pending_since IS NOT NULL";
    assert_eq!(world.count(waiting).await, 0);

    // The same account at the same time is one person.
    let account = world.account("Eve", false).await;
    let (first, second) =
        tokio::join!(world.signup.enroll(&account), world.signup.enroll(&account));
    assert_eq!(first?.id, second?.id);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn staff_decide_who_joins(pool: PgPool) -> TestResult {
    let world = World::with_mode(pool, Mode::Approval).await;
    let boss = world.boss().await;
    let cy = world.account("Cy", true).await;
    let dan = world.account("Dan", true).await;
    let (first, second) = tokio::join!(world.signup.join(&cy, None), world.signup.join(&cy, None));
    assert!(matches!(
        (first?, second?),
        (Admission::Waiting, Admission::Waiting)
    ));
    world.signup.join(&dan, None).await?;
    assert_eq!(world.outbox.subjects("Boss").len(), 1, "told once an hour");

    let requests = world.signup.requests(boss, Status::Pending, ALL).await?;
    assert_eq!(requests.total, 2);
    let of = |name: &str| {
        let request = requests.items.iter().find(|request| request.name == name);
        request.expect("request").id
    };
    let nobody = Staff {
        is_administrator: false,
        ..boss
    };
    assert_eq!(code(&world.signup.approve(nobody, of("Cy")).await), REFUSED);
    world.signup.decline(boss, of("Dan")).await?;
    assert!(matches!(
        world.signup.join(&dan, None).await?,
        Admission::Declined
    ));
    let approved = world.signup.approve(boss, of("Cy")).await?;
    assert_eq!(approved.decided.map(|(_, by)| by), Some(boss.person));
    assert_eq!(world.outbox.subjects("Cy").len(), 1);
    let active = world.accounts.active(&[cy.id, dan.id]).await?;
    assert_eq!(active.into_iter().collect::<Vec<_>>(), [cy.id]);
    // A decline can be taken back.
    world.signup.approve(boss, of("Dan")).await?;
    assert_eq!(
        world
            .signup
            .requests(boss, Status::Approved, ALL)
            .await?
            .total,
        2
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn administrators_change_the_rules(pool: PgPool) -> TestResult {
    let world = World::with_mode(pool, Mode::Closed).await;
    let boss = world.boss().await;
    let cy = world.account("Cy", true).await;
    assert_eq!(code(&world.signup.join(&cy, None).await), REFUSED);
    assert_eq!(world.signup.settings(boss).await?.updated, None);

    let policy = Policy::new(Mode::Approval, ["Example.com"])?;
    let saved = world.signup.change_settings(boss, policy.clone()).await?;
    assert_eq!(world.signup.settings(boss).await?, saved);
    let cy = world.account("Cy", true).await;
    let joined = world.signup.join(&cy, None).await?;
    assert!(
        matches!(joined, Admission::Joined(_)),
        "on the allowed list"
    );

    let manager = Staff {
        is_administrator: false,
        is_manager: true,
        ..boss
    };
    assert_eq!(
        code(&world.signup.change_settings(manager, policy).await),
        REFUSED
    );
    assert!(
        world
            .signup
            .requests(manager, Status::Pending, ALL)
            .await
            .is_ok()
    );
    let unknown = world.signup.approve(boss, uuid::Uuid::new_v4()).await;
    assert_eq!(code(&unknown), NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn old_requests_are_forgotten(pool: PgPool) -> TestResult {
    let world = World::with_mode(pool, Mode::Approval).await;
    let cy = world.account("Cy", true).await;
    world.signup.join(&cy, None).await?;
    world.clock.advance(SignedDuration::from_hours(24 * 29));
    world.signup.clean_up().await?;
    assert_eq!(world.count("SELECT count(*) FROM join_requests").await, 1);
    world.clock.advance(SignedDuration::from_hours(24 * 2));
    world.signup.clean_up().await?;
    assert_eq!(world.count("SELECT count(*) FROM join_requests").await, 0);
    Ok(())
}
