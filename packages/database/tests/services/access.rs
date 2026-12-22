use fairshare_core::domains::activity::ActivityFilter;
use fairshare_core::domains::expense::{ExpenseInput, PaymentInput};
use fairshare_core::domains::group::Invitee;
use fairshare_core::domains::stats::StatsQuery;
use jiff::SignedDuration;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{ALL, CONFLICT, NOT_FOUND, TestResult, World, code, even, filter, named};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn outsiders_find_nothing(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let mal = world.sign_in("Mal").await;
    let rent = world.shared(ada, ben, Some(flat)).await;
    let (comment, _) = world.expenses.comment(ada, rent.id, "Paid").await?;

    let groups = &world.groups;
    let expenses = &world.expenses;
    let invitee = Invitee {
        name: "Eve".to_owned(),
        ..Invitee::default()
    };
    let mut in_group = filter(mal);
    in_group.group = Some(flat);
    let edit = even(Some(flat), ada, &[ada, ben]);
    let answers = [
        code(&groups.get(mal, flat).await),
        code(&groups.update(mal, flat, named("Mine")).await),
        code(&groups.delete(mal, flat).await),
        code(&groups.add_member(mal, flat, invitee).await),
        code(&groups.remove_member(mal, flat, ben).await),
        code(&groups.balances(mal, flat).await),
        code(&expenses.list(&in_group).await),
        code(&expenses.get(mal, rent.id).await),
        code(&expenses.update(mal, rent.id, edit).await),
        code(&expenses.delete(mal, rent.id).await),
        code(&expenses.restore(mal, rent.id).await),
        code(&expenses.comments(mal, rent.id, ALL).await),
        code(&expenses.comment(mal, rent.id, "Hello").await),
        code(&expenses.delete_comment(mal, comment.id).await),
        code(
            &expenses
                .export::<()>(mal, flat, |_: &mut (), _| {}, |_: &mut (), _| {})
                .await,
        ),
        code(&world.invites.create(mal, flat).await),
        code(&world.invites.list(mal, flat, ALL).await),
        code(&world.friends.get(ada, mal).await),
    ];
    for (index, answer) in answers.iter().enumerate() {
        assert_eq!(answer, NOT_FOUND, "operation {index}");
    }
    assert_eq!(
        code(&expenses.delete_comment(ben, comment.id).await),
        "FORBIDDEN"
    );
    assert_eq!(expenses.comments(ada, rent.id, ALL).await?.total, 1);

    let stats = StatsQuery {
        person: mal,
        group: Some(flat),
        currency: String::new(),
        from: None,
        to: None,
    };
    assert_eq!(code(&world.stats.summary(stats).await), NOT_FOUND);
    let feed = ActivityFilter {
        person: mal,
        group: Some(flat),
        expense: None,
        page: ALL,
    };
    assert_eq!(world.activity.list(feed).await?.total, 0);

    // A stranger's id and one that does not exist get the same answer.
    let pay = |to| PaymentInput {
        from: mal,
        to,
        amount: 100,
        ..PaymentInput::default()
    };
    let unknown = expenses.record_payment(mal, pay(Uuid::new_v4())).await;
    let stranger = expenses.record_payment(mal, pay(ada)).await;
    assert_eq!(
        unknown.expect_err("unknown").to_string(),
        stranger.expect_err("stranger").to_string()
    );
    Ok(())
}

/// Members do everything, people who left keep reading what they were part of, and nobody else
/// sees anything.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn former_members_only_read_their_own(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let dee = world.sign_in("Dee").await;
    let invitee = Invitee {
        email: "dee@example.com".to_owned(),
        ..Invitee::default()
    };
    world.groups.add_member(ada, flat, invitee).await?;
    let rent = world.shared(ada, ben, Some(flat)).await;
    assert!(
        world.expenses.get(dee, rent.id).await.is_ok(),
        "a member without a share"
    );
    world.pay(ben, ada, Some(flat)).await?;
    for person in [ben, dee] {
        world.groups.remove_member(ada, flat, person).await?;
    }

    assert_eq!(code(&world.expenses.get(dee, rent.id).await), NOT_FOUND);
    assert_eq!(world.expenses.list(&filter(dee)).await?.total, 0);
    let seen = world.expenses.get(ben, rent.id).await?;
    assert_eq!(seen.total, 10_000);
    assert_eq!(world.expenses.list(&filter(ben)).await?.total, 2);
    assert_eq!(world.expenses.comments(ben, rent.id, ALL).await?.total, 0);

    let edit = even(Some(flat), ada, &[ada]);
    for answer in [
        code(&world.expenses.update(ben, rent.id, edit).await),
        code(&world.expenses.delete(ben, rent.id).await),
        code(&world.expenses.comment(ben, rent.id, "Still here").await),
        code(&world.friends.get(ada, ben).await),
    ] {
        assert_eq!(answer, NOT_FOUND);
    }
    // Either would leave someone who can no longer settle with a debt.
    assert_eq!(code(&world.expenses.delete(ada, rent.id).await), CONFLICT);
    let without_ben = even(Some(flat), ada, &[ada]);
    assert_eq!(
        code(&world.expenses.update(ada, rent.id, without_ben).await),
        CONFLICT
    );
    let sheet = world.groups.balances(ada, flat).await?;
    assert!(sheet.debts.is_empty());

    world.clock.advance(SignedDuration::from_hours(1));
    let before = world.feed(ben).await.len();
    world.groups.update(ada, flat, named("New flat")).await?;
    assert_eq!(
        world.feed(ben).await.len(),
        before,
        "nothing new after leaving"
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn lists_filter_what_people_see(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let cy = world.sign_in("Cy").await;
    world.friends.add(ada, "cy@example.com", "").await?;
    world.shared(ada, ben, Some(flat)).await;
    let taxi = ExpenseInput {
        description: "50% taxi_ride".to_owned(),
        notes: "Airport".to_owned(),
        category: "transport.taxi".to_owned(),
        date: "2026-03-10".to_owned(),
        ..even(None, ada, &[ada, cy])
    };
    let taxi = world.expenses.create(ada, taxi).await?;
    world.pay(ben, ada, Some(flat)).await?;

    let total = async |change: &dyn Fn(&mut _)| {
        let mut filter = filter(ada);
        change(&mut filter);
        world.expenses.list(&filter).await.map(|page| page.total)
    };
    use fairshare_core::domains::expense::{ExpenseFilter as Filter, Kind};
    assert_eq!(total(&|_: &mut Filter| {}).await?, 3);
    assert_eq!(total(&|f: &mut Filter| f.group = Some(flat)).await?, 2);
    assert_eq!(total(&|f: &mut Filter| f.friend = Some(cy)).await?, 1);
    assert_eq!(
        total(&|f: &mut Filter| f.query = "AIRPORT".into()).await?,
        1
    );
    assert_eq!(total(&|f: &mut Filter| f.query = "0% t".into()).await?, 1);
    assert_eq!(
        total(&|f: &mut Filter| f.query = "taxi%ride".into()).await?,
        0
    );
    assert_eq!(
        total(&|f: &mut Filter| f.category = "transport.taxi".into()).await?,
        1
    );
    assert_eq!(
        total(&|f: &mut Filter| f.kind = Some(Kind::Payment)).await?,
        1
    );
    let day = jiff::civil::date(2026, 3, 10);
    assert_eq!(total(&|f: &mut Filter| f.from = Some(day)).await?, 2);
    assert_eq!(total(&|f: &mut Filter| f.to = Some(day)).await?, 2);

    world.expenses.delete(ada, taxi.id).await?;
    assert_eq!(total(&|_: &mut Filter| {}).await?, 2);
    assert_eq!(total(&|f: &mut Filter| f.deleted = true).await?, 3);

    let mut page = filter(ada);
    page.page.limit = Some(1);
    page.page.offset = 1;
    let page = world.expenses.list(&page).await?;
    assert_eq!((page.items.len(), page.total), (1, 2));
    assert_eq!(page.items[0].description, "Rent");
    assert_eq!(page.items[0].shares.len(), 2);
    Ok(())
}
