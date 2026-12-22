use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::Method;
use fairshare_core::DomainResult;
use fairshare_core::ports::assistant::{
    Assistant, DraftExtract, DraftInput, ReceiptExtract, ReceiptInput,
};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{Options, PIXEL, Server, TestResult, text};

/// Reads everything as rent of 1000 and keeps what it was asked.
#[derive(Default)]
struct Rent {
    calls: AtomicUsize,
    currencies: Mutex<Vec<Option<&'static str>>>,
}

#[async_trait]
impl Assistant for Rent {
    async fn read_receipt(&self, input: ReceiptInput) -> DomainResult<ReceiptExtract> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.currencies.lock().expect("list").push(input.currency);
        Ok(ReceiptExtract {
            total: "1000".to_owned(),
            ..ReceiptExtract::default()
        })
    }

    async fn draft_expense(&self, _: DraftInput) -> DomainResult<DraftExtract> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(DraftExtract {
            description: "Rent".to_owned(),
            amount: "1000".to_owned(),
            ..DraftExtract::default()
        })
    }
}

async fn assisted(pool: PgPool, limit: &'static str) -> (Server, Arc<Rent>) {
    let rent = Arc::new(Rent::default());
    let options = Options {
        settings: vec![("AI_RATE_LIMIT", limit)],
        assistant: Some(rent.clone()),
        ..Options::default()
    };
    (Server::with(pool, options).await, rent)
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn scans_and_drafts_share_one_budget(pool: PgPool) -> TestResult {
    let (server, rent) = assisted(pool, "3").await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let receipt = server.upload(&ada.token, "file", PIXEL).await.json(201);
    let scan = format!("/receipts/{}/scan", text(&receipt["data"]["id"]));
    let words = json!({ "text": "Lunch 12.50" });

    for body in [Value::Null, json!({ "currency": "JPY" })] {
        server
            .call(Method::POST, &scan, &ada.token, body)
            .await
            .json(200);
    }
    let draft = async |token: &str| {
        server
            .call(Method::POST, "/ai/expense-draft", token, words.clone())
            .await
    };
    draft(&ada.token).await.json(200);
    let requests = vec![
        (Method::POST, scan, Value::Null),
        (Method::POST, "/ai/expense-draft".to_owned(), words.clone()),
    ];
    server
        .refuses(&ada.token, (429, "RATE_LIMITED"), requests)
        .await;
    assert_eq!(rent.calls.load(Ordering::Relaxed), 3);
    assert_eq!(rent.currencies.lock().expect("list")[1], Some("JPY"));
    draft(&ben.token).await.json(200);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_draft_starts_with_the_group_default(pool: PgPool) -> TestResult {
    let (server, _) = assisted(pool, "30").await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let group = server.group(&ada, "Flat", &["ben"]).await;
    for (method, entered, plain) in [
        ("percent", ["60", "40"], ["60", "40"]),
        ("shares", [".5", "1."], ["0.5", "1"]),
    ] {
        let values = json!({ &ada.id: entered[0], &ben.id: entered[1] });
        let patch = json!({ "defaultSplit": { "method": method, "values": values } });
        let path = format!("/groups/{group}");
        server
            .call(Method::PATCH, &path, &ada.token, patch)
            .await
            .json(200);

        let input = json!({ "text": "rent 1000", "groupId": group });
        let draft = server
            .call(Method::POST, "/ai/expense-draft", &ada.token, input)
            .await;
        let draft = draft.json(200)["data"].clone();
        assert_eq!(draft["splitMethod"], method);
        assert_eq!(draft["total"], 100_000);
        for (person, value) in [(&ada.id, plain[0]), (&ben.id, plain[1])] {
            let splits = draft["splits"].as_array().expect("splits");
            let split = splits.iter().find(|split| split["userId"] == **person);
            assert_eq!(split.expect("split")["value"], value);
        }
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn pictures_are_checked_and_served_privately(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let mut large = PIXEL.to_vec();
    large.resize(11 << 20, 0);
    large.push(0);
    for (field, data, status) in [
        ("file", large.as_slice(), 413),
        ("note", PIXEL, 400),
        (
            "file",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".as_slice(),
            400,
        ),
    ] {
        let reply = server.upload(&ada.token, field, data).await;
        reply.json(status);
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM receipts")
        .fetch_one(&server.pool)
        .await?;
    assert_eq!(stored, 0);

    let receipt = server.upload(&ada.token, "file", PIXEL).await.json(201);
    let path = format!("/receipts/{}", text(&receipt["data"]["id"]));
    let picture = server
        .call(Method::GET, &path, &ada.token, Value::Null)
        .await;
    assert_eq!(
        (picture.status.as_u16(), picture.bytes.as_slice()),
        (200, PIXEL)
    );
    assert_eq!(picture.header("content-type"), "image/png");
    assert_eq!(picture.header("cache-control"), "private, max-age=86400");
    assert_eq!(
        picture.header("content-security-policy"),
        "default-src 'none'"
    );

    sqlx::query("DELETE FROM blobs")
        .execute(&server.pool)
        .await?;
    let lost = server
        .call(Method::GET, &path, &ada.token, Value::Null)
        .await;
    assert_eq!(lost.json(404)["code"], "ENTITY_NOT_FOUND");
    assert_eq!(lost.header("cache-control"), "no-store");
    Ok(())
}
