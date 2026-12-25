use axum::body::Body;
use axum::http::{Method, StatusCode};
use futures_util::stream;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{Server, TestResult, V1, expense, request};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn imports_are_counted_per_person(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let import = async |token: &str| {
        let id = Uuid::new_v4();
        let bundle = json!({ "meId": id, "people": [{ "id": id, "name": "Me" }] });
        server.call(Method::POST, "/import", token, bundle).await
    };
    for _ in 0..10 {
        import(&ada.token).await.json(200);
    }
    let refused = import(&ada.token).await;
    assert_eq!(refused.json(429)["code"], "RATE_LIMITED");
    import(&ben.token).await.json(200);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn reaching_people_shares_one_budget(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    server
        .post("/groups", &ada.token, json!({ "name": "Trip" }))
        .await;
    for index in 1..20 {
        let friend = json!({ "name": format!("Person {index}") });
        server.post("/friends", &ada.token, friend).await;
    }
    let requests = vec![
        (
            Method::POST,
            "/friends".to_owned(),
            json!({ "name": "Sam" }),
        ),
        (
            Method::POST,
            "/groups".to_owned(),
            json!({ "name": "Club" }),
        ),
        (
            Method::POST,
            "/reminders".to_owned(),
            json!({ "userId": ben.id }),
        ),
    ];
    server
        .refuses(&ada.token, (429, "RATE_LIMITED"), requests)
        .await;
    server.get("/friends", &ada.token).await;
    server
        .post("/friends", &ben.token, json!({ "name": "Sam" }))
        .await;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn expense_writes_share_one_budget(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let input = expense(None, 1000, &ada.id, &[&ada.id]);
    // The budget counts requests, also those the rules refuse.
    let mut refused = input.clone();
    refused["currency"] = json!("nope");
    for _ in 0..300 {
        let reply = server
            .call(Method::POST, "/expenses", &ada.token, refused.clone())
            .await;
        assert_eq!(reply.status, 400);
    }
    let payment =
        json!({ "fromUserId": ada.id, "toUserId": ben.id, "amount": 1, "currency": "EUR" });
    let requests = vec![
        (Method::POST, "/expenses".to_owned(), input.clone()),
        (Method::PUT, format!("/expenses/{}", Uuid::new_v4()), input),
        (Method::POST, "/payments".to_owned(), payment),
    ];
    server
        .refuses(&ada.token, (429, "RATE_LIMITED"), requests)
        .await;
    let own = expense(None, 1000, &ben.id, &[&ben.id]);
    server.post("/expenses", &ben.token, own).await;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn invite_previews_are_counted_per_address(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let preview = |forwarded: String| {
        let mut request = request(
            Method::GET,
            &format!("{V1}/invites/unknown"),
            "",
            Value::Null,
        );
        let value = forwarded.parse().expect("header");
        request.headers_mut().insert("x-forwarded-for", value);
        server.send(request)
    };
    // What the client itself writes in front does not make it another client.
    for index in 0..30 {
        let reply = preview(format!("192.0.2.{index}, 203.0.113.9")).await;
        assert_eq!(reply.status, 404, "{}", reply.text());
    }
    let refused = preview("192.0.2.99, 203.0.113.9".to_owned()).await;
    assert_eq!(refused.status, 429);
    assert_eq!(preview("203.0.113.10".to_owned()).await.status, 404);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn large_bodies_are_refused(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let body = json!({ "name": "x".repeat(1 << 20) });
    let reply = server.call(Method::POST, "/groups", &ada.token, body).await;
    assert_eq!(reply.json(413)["code"], "PAYLOAD_TOO_LARGE");
    // Encrypted records and an import may be larger than other bodies.
    let records = format!("/sealed/{}/records", Uuid::new_v4());
    let body = json!({ "records": [], "ignored": "x".repeat(3 << 20) });
    let reply = server.call(Method::POST, &records, &ada.token, body).await;
    assert_eq!(reply.json(404)["code"], "ENTITY_NOT_FOUND");
    let id = Uuid::new_v4();
    let bundle = json!({ "meId": id, "people": [{ "id": id, "name": "Me" }],
        "ignored": "x".repeat(3 << 20) });
    let reply = server
        .call(Method::POST, "/import", &ada.token, bundle)
        .await;
    assert_eq!(reply.status, 200, "{}", reply.text());
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_body_held_back_past_the_sign_out_changes_nothing(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    for (path, input) in [("/groups", json!({ "name": "Trip" })), ("/join", json!({}))] {
        let token = server.session("ada@example.com").await;
        let (asked, reading) = tokio::sync::oneshot::channel();
        let (release, held) = tokio::sync::oneshot::channel::<String>();
        let mut request = request(Method::POST, &format!("{V1}{path}"), &token, input.clone());
        *request.body_mut() = Body::from_stream(stream::once(async move {
            // Reading the body means that the token was good so far.
            asked.send(()).expect("a test that waits");
            held.await
        }));
        let sign_out = async {
            reading.await.expect("a guard that reads the body");
            let ended = server
                .at(Method::POST, "/api/auth/logout", &token, Value::Null)
                .await;
            assert_eq!(ended.status, StatusCode::NO_CONTENT, "{}", ended.text());
            release.send(input.to_string()).expect("a guard that waits");
        };
        let (reply, ()) = tokio::join!(server.send(request), sign_out);
        assert_eq!(reply.json(401)["code"], "UNAUTHORIZED", "{path}");
    }
    assert_eq!(server.get("/groups", &ada.token).await["total"], 0);
    Ok(())
}
