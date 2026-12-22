use std::sync::Arc;

use fairshare_core::domains::expense::ExpenseInput;
use fairshare_core::domains::receipt::ReceiptService;
use fairshare_database::SqlxBlobStore;
use jiff::SignedDuration;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{INVALID, NOT_FOUND, TestResult, World, code, even};

fn png() -> Vec<u8> {
    let mut image = b"\x89PNG\r\n\x1a\n".to_vec();
    image.resize(64, 0);
    image
}

fn service(world: &World) -> ReceiptService {
    let blobs = Arc::new(SqlxBlobStore::new(world.pool.clone()));
    ReceiptService::new(world.runtime.clone(), blobs, None)
}

fn with(receipt: Uuid, group: Uuid, people: &[Uuid]) -> ExpenseInput {
    ExpenseInput {
        receipt: Some(receipt),
        ..even(Some(group), people[0], people)
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn receipts_follow_their_expense(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let receipts = service(&world);
    assert_eq!(code(&receipts.upload(ada, b"%PDF".to_vec()).await), INVALID);
    let receipt = receipts.upload(ada, png()).await?;
    assert_eq!(receipts.open(ada, receipt.id).await?.1, png());
    assert_eq!(code(&receipts.open(ben, receipt.id).await), NOT_FOUND);
    let theirs = world
        .expenses
        .create(ben, with(receipt.id, flat, &[ben, ada]))
        .await;
    assert_eq!(code(&theirs), INVALID, "only the uploader attaches it");

    let rent = world
        .expenses
        .create(ada, with(receipt.id, flat, &[ada, ben]))
        .await?;
    assert_eq!(receipts.open(ben, receipt.id).await?.1, png());
    // Ben can edit the expense and keep it.
    let mut edit = with(receipt.id, flat, &[ada, ben]);
    edit.description = "Rent and water".to_owned();
    world.expenses.update(ben, rent.id, edit).await?;
    let mal = world.sign_in("Mal").await;
    assert_eq!(code(&receipts.open(mal, receipt.id).await), NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn unused_receipts_go(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let receipts = service(&world);
    let used = receipts.upload(ada, png()).await?;
    let unused = receipts.upload(ada, png()).await?;
    let rent = world
        .expenses
        .create(ada, with(used.id, flat, &[ada, ben]))
        .await?;
    world.expenses.delete(ada, rent.id).await?;
    receipts.clean_up().await?;
    assert_eq!(
        world.count("SELECT count(*) FROM blobs").await,
        2,
        "still new"
    );
    world.clock.advance(SignedDuration::from_hours(25));
    receipts.clean_up().await?;
    assert_eq!(code(&receipts.open(ada, unused.id).await), NOT_FOUND);
    receipts.open(ada, used.id).await?;
    assert_eq!(world.count("SELECT count(*) FROM blobs").await, 1);
    Ok(())
}

/// The clean-up and an expense that takes the receipt at the same moment agree.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn attached_receipts_never_go(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    let receipts = service(&world);
    for _ in 0..10 {
        let receipt = receipts.upload(ada, png()).await?;
        world.clock.advance(SignedDuration::from_hours(25));
        let (attached, cleaned) = tokio::join!(
            world
                .expenses
                .create(ada, with(receipt.id, flat, &[ada, ben])),
            receipts.clean_up()
        );
        cleaned?;
        let opened = receipts.open(ada, receipt.id).await;
        assert_eq!(attached.is_ok(), opened.is_ok(), "{attached:?}");
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn waiting_receipts_are_capped(pool: PgPool) -> TestResult {
    let (world, ada, _, _) = World::flat(pool).await;
    let receipts = service(&world);
    let uploads = (0..60).map(|_| receipts.upload(ada, png()));
    let saved = futures_util::future::join_all(uploads).await;
    assert_eq!(saved.iter().filter(|saved| saved.is_ok()).count(), 50);
    assert_eq!(world.count("SELECT count(*) FROM blobs").await, 50);
    Ok(())
}
