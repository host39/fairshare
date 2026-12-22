use fairshare_core::domains::category::CategoryInput;
use fairshare_core::domains::expense::{ExpenseInput, Item, Kind, Method, PaymentInput};
use fairshare_core::domains::group::GroupPatch;
use fairshare_core::domains::person::PersonPatch;
use fairshare_core::domains::stats::StatsQuery;
use jiff::SignedDuration;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{ALL, CONFLICT, INVALID, TestResult, World, code, even, filter};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn everything_about_an_expense_is_kept(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let input = ExpenseInput {
        description: "Dinner".to_owned(),
        notes: "With wine".to_owned(),
        category: "food.dining".to_owned(),
        method: "itemized".to_owned(),
        items: vec![
            Item {
                name: "Soup".to_owned(),
                amount: 3000,
                people: vec![ada],
            },
            Item {
                name: "Fish".to_owned(),
                amount: 6000,
                people: vec![ada, ben],
            },
        ],
        tax: 600,
        tip: 400,
        recurrence: "monthly".to_owned(),
        splits: Vec::new(),
        ..even(Some(flat), ada, &[])
    };
    let saved = world.expenses.create(ada, input).await?;
    assert_eq!(saved.method, Method::Itemized);
    let read = world.expenses.get(ben, saved.id).await?;
    assert_eq!(read, saved);
    assert_eq!(
        read.shares.iter().map(|share| share.owed).sum::<i64>(),
        10_000
    );

    world.expenses.comment(ben, saved.id, "Tasty").await?;
    assert_eq!(world.expenses.get(ada, saved.id).await?.comments, 1);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn edits_check_the_version(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let rent = world.shared(ada, ben, Some(flat)).await;
    let edit = |total, seen| {
        let mut input = even(Some(flat), ada, &[ada, ben]);
        input.total = total;
        input.payers[0].amount = total;
        input.updated_at = seen;
        input
    };
    let seen = Some(rent.updated_at);
    world.clock.advance(SignedDuration::from_mins(1));
    world
        .expenses
        .update(ben, rent.id, edit(11_000, seen))
        .await?;
    world.clock.advance(SignedDuration::from_mins(1));
    let stale = world
        .expenses
        .update(ada, rent.id, edit(12_000, seen))
        .await;
    assert_eq!(code(&stale), CONFLICT);
    let read = world.expenses.get(ada, rent.id).await?;
    assert_eq!((read.total, read.updated_by), (11_000, ben));
    assert_eq!(read.shares[0].owed, 5500);
    world
        .expenses
        .update(ada, rent.id, edit(12_000, None))
        .await?;

    world.expenses.delete(ben, rent.id).await?;
    let gone = world
        .expenses
        .update(ada, rent.id, edit(13_000, None))
        .await;
    assert_eq!(code(&gone), CONFLICT);
    assert!(
        world
            .expenses
            .restore(ada, rent.id)
            .await?
            .deleted_at
            .is_none()
    );
    Ok(())
}

/// An edit and a delete at the same moment never bring the expense back.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn an_edit_never_undoes_a_delete(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    for _ in 0..10 {
        let rent = world.shared(ada, ben, Some(flat)).await;
        let mut edit = even(Some(flat), ada, &[ada, ben]);
        edit.description = "Edited".to_owned();
        let (updated, deleted) = tokio::join!(
            world.expenses.update(ada, rent.id, edit),
            world.expenses.delete(ben, rent.id)
        );
        deleted?;
        assert!(["ok", CONFLICT].contains(&code(&updated).as_str()));
        assert!(world.expenses.get(ada, rent.id).await?.deleted_at.is_some());
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn the_currency_comes_from_the_group_or_the_person(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let currency = |code: &str| Some(code.to_owned());
    let mine = PersonPatch {
        default_currency: currency("INR"),
        ..PersonPatch::default()
    };
    world.people.update(ada, mine).await?;
    let ours = GroupPatch {
        default_currency: currency("EUR"),
        ..GroupPatch::default()
    };
    world.groups.update(ada, flat, ours).await?;
    let lunch = |group| ExpenseInput {
        currency: String::new(),
        ..even(group, ada, &[ada, ben])
    };
    assert_eq!(
        world
            .expenses
            .create(ada, lunch(Some(flat)))
            .await?
            .currency,
        "EUR"
    );
    assert_eq!(
        world.expenses.create(ada, lunch(None)).await?.currency,
        "INR"
    );
    let payment = PaymentInput {
        group: Some(flat),
        from: ben,
        to: ada,
        amount: 1000,
        ..PaymentInput::default()
    };
    let payment = world.expenses.record_payment(ada, payment).await?;
    assert_eq!((payment.currency, payment.kind), ("EUR", Kind::Payment));
    Ok(())
}

/// A device that got no answer sends the same thing again.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn sending_twice_saves_once(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let rent = ExpenseInput {
        id: Some(Uuid::new_v4()),
        ..even(Some(flat), ada, &[ada, ben])
    };
    let (first, second) = tokio::join!(
        world.expenses.create(ada, rent.clone()),
        world.expenses.create(ada, rent.clone())
    );
    assert_eq!(first?.id, second?.id);
    assert_eq!(world.count("SELECT count(*) FROM expenses").await, 1);
    let created = world.feed(ben).await;
    let created = created
        .iter()
        .filter(|kind| kind.as_str() == "expense.created");
    assert_eq!(created.count(), 1);

    let elsewhere = ExpenseInput {
        group: None,
        ..rent.clone()
    };
    assert_eq!(code(&world.expenses.create(ada, elsewhere).await), CONFLICT);
    let payment = PaymentInput {
        id: rent.id,
        group: Some(flat),
        from: ben,
        to: ada,
        amount: 500,
        ..PaymentInput::default()
    };
    let payment = world.expenses.record_payment(ada, payment).await;
    assert_eq!(code(&payment), CONFLICT);
    let mal = world.sign_in("Mal").await;
    assert_eq!(code(&world.expenses.create(mal, rent).await), CONFLICT);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn debts_need_connected_people(pool: PgPool) -> TestResult {
    let world = World::new(pool).await;
    let xia = world.sign_in("Xia").await;
    let ada = world.sign_in("Ada").await;
    let ben = world.sign_in("Ben").await;
    for email in ["ada@example.com", "ben@example.com"] {
        world.friends.add(xia, email, "").await?;
    }
    let concert = even(None, ada, &[ben, xia]);
    let refused = world.expenses.create(xia, concert.clone()).await;
    assert_eq!(code(&refused), INVALID);
    assert_eq!(world.expenses.list(&filter(ben)).await?.total, 0);
    world
        .expenses
        .create(xia, even(None, xia, &[xia, ada, ben]))
        .await?;

    world.friends.add(ada, "ben@example.com", "").await?;
    world.expenses.create(xia, concert).await?;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn categories_belong_to_who_made_them(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let input = |name: &str| CategoryInput {
        name: Some(name.to_owned()),
        ..CategoryInput::default()
    };
    let plants = world.categories.create(ada, input("Plants")).await?;
    let custom = async |person| {
        let list = world.categories.list(person, ALL).await?;
        let custom = list
            .items
            .iter()
            .filter(|category| category.owner.is_some());
        Ok::<_, fairshare_core::DomainError>(custom.count())
    };
    assert_eq!((custom(ada).await?, custom(ben).await?), (1, 0));
    let rent = ExpenseInput {
        category: plants.id.clone(),
        ..even(Some(flat), ada, &[ada, ben])
    };
    let theirs = world.expenses.create(ben, rent.clone()).await;
    assert_eq!(code(&theirs), INVALID);
    let rent = world.expenses.create(ada, rent).await?;
    assert_eq!(custom(ben).await?, 1, "on an expense Ben sees");
    let renamed = world
        .categories
        .update(ben, &plants.id, input("Mine"))
        .await;
    assert_ne!(code(&renamed), "ok");

    world.categories.delete(ada, &plants.id).await?;
    assert_eq!((custom(ada).await?, custom(ben).await?), (0, 0));
    assert_eq!(world.expenses.get(ada, rent.id).await?.category, plants.id);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn statistics_leave_out_payments(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    world.shared(ada, ben, Some(flat)).await;
    world.pay(ben, ada, Some(flat)).await?;
    let mut old = even(Some(flat), ben, &[ada, ben]);
    old.date = "2026-02-01".to_owned();
    old.category = "transport.taxi".to_owned();
    world.expenses.create(ben, old).await?;

    let query = |group| StatsQuery {
        person: ada,
        group,
        currency: "EUR".to_owned(),
        from: None,
        to: None,
    };
    let group = world.stats.summary(query(Some(flat))).await?;
    assert_eq!(group.total, 20_000);
    let paid = group
        .members
        .iter()
        .map(|member| (member.paid, member.owed));
    assert_eq!(paid.collect::<Vec<_>>(), [(10_000, 10_000); 2]);
    let mine = world.stats.summary(query(None)).await?;
    assert_eq!((mine.total, mine.members.len()), (10_000, 0));
    let months = mine
        .months
        .iter()
        .map(|month| (month.month.as_str(), month.amount));
    let months: Vec<_> = months.filter(|(_, amount)| *amount > 0).collect();
    assert_eq!(months, [("2026-02", 5000), ("2026-03", 5000)]);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn exports_every_expense_once(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    // More than one page, all with the same date and time.
    for _ in 0..205 {
        world.shared(ada, ben, Some(flat)).await;
    }
    let (name, rows) = world
        .expenses
        .export::<Vec<i64>>(ada, flat, |_, _| {}, |rows, row| rows.push(row.total))
        .await?;
    assert_eq!((name.as_str(), rows.len()), ("Flat", 205));
    Ok(())
}
