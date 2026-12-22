use std::collections::BTreeMap;

use fairshare_core::domains::activity::Kind;
use fairshare_core::domains::group::{
    DefaultSplit, GroupPatch, Invitee, MAX_MEMBERS, NewGroup, SplitMethod,
};
use fairshare_core::domains::person::Status;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{ALL, CONFLICT, INVALID, NOT_FOUND, TestResult, World, code, even, named};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn unsettled_groups_keep_everyone(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    world.shared(ada, ben, Some(flat)).await;
    let groups = &world.groups;
    for answer in [
        code(&groups.remove_member(ada, flat, ben).await),
        code(&groups.remove_member(ben, flat, ben).await),
        code(&groups.remove_member(ada, flat, ada).await),
        code(&groups.delete(ada, flat).await),
    ] {
        assert_eq!(answer, CONFLICT);
    }
    world.pay(ben, ada, Some(flat)).await?;
    groups.remove_member(ada, flat, ben).await?;
    assert_eq!(groups.get(ada, flat).await?.group.members, [ada]);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn only_the_creator_deletes_while_there(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    assert_eq!(code(&world.groups.delete(ben, flat).await), "FORBIDDEN");
    world.groups.remove_member(ada, flat, ada).await?;
    world.groups.delete(ben, flat).await?;
    assert!(world.feed(ben).await.contains(&Kind::GroupDeleted));
    assert_eq!(world.count("SELECT count(*) FROM groups").await, 0);
    Ok(())
}

/// Someone who can sign in always stays, also when the last two leave at once.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn the_last_member_stays(pool: PgPool) -> TestResult {
    let (world, ada, ben, _) = World::flat(pool).await;
    for _ in 0..5 {
        let trip = world
            .group(ada, "Trip", &["ben@example.com"])
            .await
            .group
            .id;
        let sam = Invitee {
            name: "Sam".to_owned(),
            ..Invitee::default()
        };
        world.groups.add_member(ada, trip, sam).await?;
        let (first, second) = tokio::join!(
            world.groups.remove_member(ada, trip, ada),
            world.groups.remove_member(ben, trip, ben)
        );
        let mut answers = [code(&first), code(&second)];
        answers.sort();
        assert_eq!(answers, [CONFLICT, "ok"]);
        let stayed = if first.is_ok() { ben } else { ada };
        assert_eq!(
            code(&world.groups.remove_member(stayed, trip, stayed).await),
            CONFLICT
        );
        world.groups.delete(stayed, trip).await?;
    }
    Ok(())
}

/// A removal, or the end of a group, and an expense at the same moment never leave a debt behind.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn nobody_leaves_with_a_new_debt(pool: PgPool) -> TestResult {
    let (world, ada, ben, _) = World::flat(pool).await;
    for round in 0..12 {
        let trip = world
            .group(ada, "Trip", &["ben@example.com"])
            .await
            .group
            .id;
        let pizza = world
            .expenses
            .create(ada, even(Some(trip), ada, &[ada, ben]));
        let (booked, left) = if round % 2 == 0 {
            tokio::join!(pizza, world.groups.remove_member(ada, trip, ben))
        } else {
            tokio::join!(pizza, world.groups.delete(ada, trip))
        };
        match (&booked, &left) {
            (Ok(expense), Err(_)) => {
                assert_eq!(code(&left), CONFLICT);
                world.expenses.get(ben, expense.id).await?;
            }
            (Err(_), Ok(())) => assert_eq!(code(&booked), INVALID),
            _ => panic!("one of the two goes through: {booked:?} {left:?}"),
        }
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn the_last_place_goes_once(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let ada = world.sign_in("Ada").await;
    let crowd = (2..MAX_MEMBERS).map(|index| Invitee {
        name: format!("Person {index}"),
        ..Invitee::default()
    });
    let input = NewGroup {
        patch: named("Crowd"),
        members: crowd.collect(),
        ..NewGroup::default()
    };
    let crowd = world.groups.create(ada, input).await?.group.id;
    let link = world.invites.create(ada, crowd).await?.token;
    let (cy, dan) = (world.sign_in("Cy").await, world.sign_in("Dan").await);
    let (first, second) = tokio::join!(
        world.invites.accept(cy, &link),
        world.invites.accept(dan, &link)
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let members = world.groups.get(ada, crowd).await?.group.members;
    assert_eq!(members.len(), MAX_MEMBERS);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn links_let_people_in(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let cy = world.sign_in("Cy").await;
    let link = world.invites.create(ben, flat).await?;
    let preview = world.invites.preview(&link.token).await?;
    assert_eq!(
        (preview.group.name.as_str(), preview.inviter.as_str()),
        ("Flat", "Ben")
    );
    assert_eq!(world.invites.list(ada, flat, ALL).await?.total, 1);
    world.invites.accept(cy, &link.token).await?;
    // Again changes nothing.
    let view = world.invites.accept(cy, &link.token).await?;
    assert_eq!(view.group.members.len(), 3);

    // A link goes when its maker leaves, also for them.
    world.groups.remove_member(ada, flat, ben).await?;
    assert_eq!(
        code(&world.invites.accept(ben, &link.token).await),
        NOT_FOUND
    );
    let dan = world.sign_in("Dan").await;
    assert_eq!(
        code(&world.invites.accept(dan, &link.token).await),
        NOT_FOUND
    );

    let link = world.invites.create(ada, flat).await?;
    world.invites.revoke(cy, flat, link.invite.id).await?;
    assert_eq!(code(&world.invites.preview(&link.token).await), NOT_FOUND);

    let link = world.invites.create(ada, flat).await?;
    let archived = GroupPatch {
        archived: Some(true),
        ..GroupPatch::default()
    };
    world.groups.update(ada, flat, archived).await?;
    assert_ne!(code(&world.invites.accept(dan, &link.token).await), "ok");
    assert_eq!(world.groups.list(ada, true, ALL).await?.total, 1);
    assert_eq!(world.groups.list(ada, false, ALL).await?.total, 0);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn links_of_disabled_accounts_stop(pool: PgPool) -> TestResult {
    let (world, _, ben, flat) = World::flat(pool).await;
    let link = world.invites.create(ben, flat).await?.token;
    sqlx::query("UPDATE auth.users SET disabled_at = now() WHERE username = 'Ben'")
        .execute(&world.pool)
        .await?;
    let cy = world.sign_in("Cy").await;
    assert_eq!(code(&world.invites.preview(&link).await), NOT_FOUND);
    assert_eq!(code(&world.invites.accept(cy, &link).await), NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn default_splits_wait_for_their_members(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let split = DefaultSplit {
        method: SplitMethod::Percent,
        values: BTreeMap::from([(ada, "62.5".to_owned()), (ben, "37.5".to_owned())]),
    };
    let patch = GroupPatch {
        default_split: Some(Some(split.clone())),
        ..GroupPatch::default()
    };
    world.groups.update(ada, flat, patch).await?;
    let view = world.groups.get(ben, flat).await?;
    assert_eq!(view.group.effective_split(), Some(&split));
    let sam = Invitee {
        name: "Sam".to_owned(),
        ..Invitee::default()
    };
    let view = world.groups.add_member(ada, flat, sam).await?;
    assert_eq!(view.group.effective_split(), None);
    let sam = view.people.iter().find(|person| person.name == "Sam");
    let sam = sam.expect("Sam");
    assert_eq!(sam.status(), Status::Placeholder);
    world.groups.remove_member(ada, flat, sam.id).await?;
    assert_eq!(
        world.groups.get(ada, flat).await?.group.effective_split(),
        Some(&split)
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn groups_are_made_whole_or_not_at_all(pool: PgPool) -> TestResult {
    let (world, ada, _, flat) = World::flat(pool).await;
    let member = |email: &str| Invitee {
        email: email.to_owned(),
        ..Invitee::default()
    };
    let input = NewGroup {
        patch: named("Trip"),
        members: vec![member("new@example.com"), member("not an email")],
        ..NewGroup::default()
    };
    assert_eq!(code(&world.groups.create(ada, input).await), INVALID);
    assert!(world.outbox.take().is_empty());
    let kept = "SELECT count(*) FROM people WHERE email = 'new@example.com'";
    assert_eq!(world.count(kept).await, 0);

    // Someone else's id is refused, one's own made once.
    let mal = world.sign_in("Mal").await;
    let input = |id| NewGroup {
        id: Some(id),
        patch: named("Mine"),
        ..NewGroup::default()
    };
    assert_eq!(code(&world.groups.create(mal, input(flat)).await), CONFLICT);
    assert_eq!(world.groups.list(mal, false, ALL).await?.total, 0);
    let id = Uuid::new_v4();
    let (first, second) = tokio::join!(
        world.groups.create(mal, input(id)),
        world.groups.create(mal, input(id))
    );
    assert_eq!(first?.group.id, second?.group.id);
    assert_eq!(world.groups.list(mal, false, ALL).await?.total, 1);
    Ok(())
}
