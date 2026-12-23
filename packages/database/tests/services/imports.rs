use std::time::Duration;

use fairshare_core::domains::category::CategoryInput;
use fairshare_core::domains::expense::{Comment, ExpenseInput, Kind};
use fairshare_core::domains::import::{
    Bundle, ImportCategory, ImportExpense, ImportGroup, ImportPerson,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{ALL, TestResult, World, code, even, filter, named};

/// A device with a group Trip shared with Dan, and one dinner in a category of its own.
fn bundle() -> Bundle {
    let [me, dan, eve, trip] = [(); 4].map(|()| Uuid::new_v4());
    let plants = format!("custom.{}", Uuid::new_v4());
    Bundle {
        me,
        people: [(dan, "Dan"), (eve, "Eve")]
            .map(|(id, name)| ImportPerson {
                id,
                name: name.to_owned(),
                email: String::new(),
            })
            .to_vec(),
        categories: vec![ImportCategory {
            input: CategoryInput {
                id: Some(plants.clone()),
                name: Some("Plants".to_owned()),
                ..CategoryInput::default()
            },
            is_deleted: true,
        }],
        groups: vec![ImportGroup {
            id: trip,
            patch: named("Trip"),
            members: vec![me, dan],
            former: vec![eve],
        }],
        expenses: vec![ImportExpense {
            kind: Kind::Expense,
            input: ExpenseInput {
                id: Some(Uuid::new_v4()),
                category: plants,
                ..even(Some(trip), me, &[me, dan, eve])
            },
        }],
        comments: Vec::new(),
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_device_brings_its_history(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let cara = world.sign_in("Cara").await;
    let bundle = bundle();
    for _ in 0..2 {
        // The second time changes nothing.
        let imported = world.imports.run(cara, bundle.clone()).await?;
        assert_eq!(imported.people[&bundle.me], cara);
    }
    assert!(world.outbox.take().is_empty());
    let list = world.expenses.list(&filter(cara)).await?;
    assert_eq!((list.total, list.items[0].shares.len()), (1, 3));
    let groups = world.groups.list(cara, false, ALL).await?;
    assert_eq!((groups.total, groups.items[0].people.len()), (1, 2));
    let categories = world.categories.list(cara, ALL).await?.items;
    assert!(categories.iter().all(|category| category.owner.is_none()));
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn nobody_writes_comments_for_another_account(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let cara = world.sign_in("Cara").await;
    let dan = world.sign_in("Dan").await;
    let mut bundle = bundle();
    let comment = |person| Comment {
        id: Uuid::new_v4(),
        expense: bundle.expenses[0].input.id.unwrap_or_default(),
        person,
        body: "I will pay all of it".to_owned(),
        created_at: jiff::Timestamp::UNIX_EPOCH,
    };
    // Dan of the device is known only by name.
    let own = vec![comment(bundle.me), comment(bundle.people[0].id)];
    let forged = comment(bundle.people[0].id);
    bundle.comments = own;
    world.imports.run(cara, bundle.clone()).await?;
    assert_eq!(world.count("SELECT count(*) FROM comments").await, 2);

    let address = world.people.get(dan).await?.email;
    bundle.people[0].email = address.unwrap_or_default();
    bundle.groups[0].id = Uuid::new_v4();
    bundle.expenses[0].input.id = Some(Uuid::new_v4());
    bundle.expenses[0].input.group = Some(bundle.groups[0].id);
    bundle.comments = vec![Comment {
        expense: bundle.expenses[0].input.id.unwrap_or_default(),
        ..forged
    }];
    let refused = world.imports.run(cara, bundle).await;
    assert_eq!(code(&refused), "VALIDATION_ERROR");
    assert_eq!(world.count("SELECT count(*) FROM comments").await, 2);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_bad_import_leaves_nothing(pool: PgPool) -> TestResult {
    let (world, ada, _, flat) = World::flat(pool).await;
    let cara = world.sign_in("Cara").await;
    let sam = world.friends.add(ada, "", "Sam").await?.person.id;

    let mut invalid = bundle();
    let mut second = invalid.expenses[0].clone();
    second.input.id = Some(Uuid::new_v4());
    second.input.total = 0;
    invalid.expenses.push(second);
    let mut group = bundle();
    group.groups[0].id = flat;
    group.expenses[0].input.group = Some(flat);
    let mut person = bundle();
    person.people[0].id = sam;
    person.groups[0].members[1] = sam;
    for (bundle, name) in [(invalid, "Rent"), (group, "Trip"), (person, "Dan")] {
        let error = world.imports.run(cara, bundle).await.expect_err(name);
        assert!(error.to_string().contains(name), "{error}");
        // The pool undoes a dropped transaction, with its lock, in the background.
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(world.groups.list(cara, false, ALL).await?.total, 0);
    assert_eq!(world.friends.list(cara, ALL).await?.total, 0);
    assert_eq!(world.expenses.list(&filter(cara)).await?.total, 0);
    assert_eq!(world.count("SELECT count(*) FROM categories").await, 0);
    Ok(())
}
