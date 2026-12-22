use fairshare_database::operations::describe::SCHEMA_TABLES;
use fairshare_database::operations::migrate::prepare;
use sqlx::PgPool;

use crate::support::{TestResult, World};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn the_registry_matches_the_schema(pool: PgPool) -> TestResult {
    prepare(&pool, true).await?;
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_name <> '_sqlx_migrations'",
    )
    .fetch_all(&pool)
    .await?;
    let private = ["vapid_keys", "quotas", "blobs"];
    for table in &tables {
        let is_listed = SCHEMA_TABLES.iter().any(|known| known.name == table);
        assert!(is_listed != private.contains(&table.as_str()), "{table}");
    }
    for table in SCHEMA_TABLES {
        assert!(tables.iter().any(|name| name == table.name));
        for column in table.omitted_columns {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM information_schema.columns
                 WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2)",
            )
            .bind(table.name)
            .bind(column.name)
            .fetch_one(&pool)
            .await?;
            assert!(exists, "{}.{}", table.name, column.name);
        }
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn the_baseline_can_be_undone(pool: PgPool) -> TestResult {
    prepare(&pool, true).await?;
    sqlx::migrate!("./migrations").undo(&pool, 0).await?;
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables
         WHERE table_schema = 'public' AND table_name <> '_sqlx_migrations'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(left, 0);
    prepare(&pool, true).await?;
    Ok(())
}

/// People keep their name in the expenses of others when their account goes, and nothing else
/// that says who they are.
#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_deleted_account_leaves_only_a_name(pool: PgPool) -> TestResult {
    let (world, ada, ben, flat) = World::flat(pool).await;
    world.shared(ada, ben, Some(flat)).await;
    let account = world.people.get(ben).await?.account_id;
    sqlx::query("DELETE FROM auth.users WHERE id = $1")
        .bind(account)
        .execute(&world.pool)
        .await?;
    let left = world.people.get(ben).await?;
    assert_eq!((left.name.as_str(), left.email), ("Ben", None));
    let sheet = world.groups.balances(ada, flat).await?;
    assert_eq!(sheet.debts.len(), 1);

    // Coming back with the same address makes someone new.
    let again = world.account("Benny", false).await;
    let account = fairshare_core::domains::person::Account {
        email: Some("ben@example.com".to_owned()),
        ..again
    };
    assert_ne!(world.signup.enroll(&account).await?.id, ben);
    Ok(())
}
