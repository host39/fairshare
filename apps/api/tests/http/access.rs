use axum::http::Method;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{PIXEL, Server, TestResult, V1, expense, text};

/// The routes that answer without a session.
const PUBLIC: [&str; 2] = ["/api/v1/config", "/api/v1/invites/{token}"];

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn every_other_route_needs_a_session(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let document = server
        .at(Method::GET, "/doc", "", Value::Null)
        .await
        .json(200);
    let paths = document["paths"].as_object().expect("paths");
    let mut checked = 0;
    for (path, operations) in paths {
        if !path.starts_with(V1) || PUBLIC.contains(&path.as_str()) {
            continue;
        }
        let mut target = path.clone();
        while let (Some(start), Some(end)) = (target.find('{'), target.find('}')) {
            target.replace_range(start..=end, "7f0c1d5e-2f0b-4c36-9d0c-3f0f6a3b1c55");
        }
        for method in operations.as_object().expect("operations").keys() {
            let method: Method = method.to_uppercase().parse()?;
            for token in ["", "not-a-session"] {
                let reply = server.at(method.clone(), &target, token, Value::Null).await;
                assert_eq!(reply.status, 401, "{method} {path} with {token:?}");
                assert_eq!(reply.json(401)["code"], "UNAUTHORIZED");
            }
            checked += 1;
        }
    }
    assert!(checked > 50, "only {checked} routes in the document");
    for path in PUBLIC {
        assert!(paths.contains_key(path), "{path}");
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn outsiders_see_nothing(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let cy = server.person("Cy").await;
    let dan = server.person("Dan").await;
    let group = server.group(&ada, "Flat", &["ben", "cy"]).await;
    let receipt = server.upload(&ada.token, "file", PIXEL).await.json(201);
    let receipt = text(&receipt["data"]["id"]);
    let mut input = expense(Some(&group), 3000, &ada.id, &[&ada.id, &ben.id]);
    input["receiptId"] = json!(receipt);
    let booked = server.post("/expenses", &ada.token, input).await;
    let booked = format!("/expenses/{}", text(&booked["data"]["id"]));
    let comments = format!("{booked}/comments");
    let note = json!({ "body": "Receipt attached" });
    let comment = server.post(&comments, &ada.token, note.clone()).await;

    // Cy is in the group but not in the expense: members see every expense.
    server.get(&booked, &cy.token).await;
    server.get(&comments, &cy.token).await;
    server.get(&format!("/receipts/{receipt}"), &cy.token).await;

    let flat = format!("/groups/{group}");
    let takeover = expense(None, 3000, &dan.id, &[&dan.id]);
    let requests = vec![
        (Method::GET, flat.clone(), Value::Null),
        (Method::PATCH, flat.clone(), json!({ "name": "Dan's" })),
        (Method::DELETE, flat.clone(), Value::Null),
        (
            Method::POST,
            format!("{flat}/members"),
            json!({ "email": "eve@example.com" }),
        ),
        (
            Method::DELETE,
            format!("{flat}/members/{}", ben.id),
            Value::Null,
        ),
        (Method::GET, format!("{flat}/balances"), Value::Null),
        (Method::GET, format!("{flat}/export"), Value::Null),
        (Method::GET, format!("{flat}/invites"), Value::Null),
        (Method::POST, format!("{flat}/invites"), Value::Null),
        (Method::GET, booked.clone(), Value::Null),
        (Method::PUT, booked.clone(), takeover),
        (Method::DELETE, booked.clone(), Value::Null),
        (Method::POST, format!("{booked}/restore"), Value::Null),
        (Method::GET, comments.clone(), Value::Null),
        (Method::POST, comments.clone(), note),
        (
            Method::DELETE,
            format!("/comments/{}", text(&comment["data"]["id"])),
            Value::Null,
        ),
        (Method::GET, format!("/receipts/{receipt}"), Value::Null),
    ];
    server
        .refuses(&dan.token, (404, "ENTITY_NOT_FOUND"), requests)
        .await;

    let kept = server.get(&booked, &ada.token).await;
    assert_eq!(kept["data"]["description"], "Groceries");
    assert_eq!(server.get("/groups", &dan.token).await["total"], 0);
    assert_eq!(server.get("/expenses", &dan.token).await["total"], 0);
    assert_eq!(server.get(&comments, &ada.token).await["total"], 1);
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn refusals_share_one_envelope(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let token = ada.token.as_str();
    for (method, path, token, body, status, code, field) in [
        (
            "GET",
            "/nothing-here",
            "",
            Value::Null,
            404,
            "NOT_FOUND",
            None,
        ),
        ("GET", "/me", "", Value::Null, 401, "UNAUTHORIZED", None),
        (
            "DELETE",
            "/config",
            "",
            Value::Null,
            405,
            "METHOD_NOT_ALLOWED",
            None,
        ),
        (
            "DELETE",
            "/me",
            token,
            Value::Null,
            405,
            "METHOD_NOT_ALLOWED",
            None,
        ),
        (
            "POST",
            "/groups",
            token,
            Value::Null,
            415,
            "UNSUPPORTED_MEDIA_TYPE",
            None,
        ),
        (
            "GET",
            "/groups/not-an-id",
            token,
            Value::Null,
            400,
            "VALIDATION_ERROR",
            None,
        ),
        (
            "GET",
            "/admin/signup",
            token,
            Value::Null,
            403,
            "FORBIDDEN",
            None,
        ),
        (
            "PATCH",
            "/me",
            token,
            json!({ "name": "x".repeat(500) }),
            400,
            "VALIDATION_ERROR",
            Some("name"),
        ),
    ] {
        let reply = server.call(method.parse()?, path, token, body).await;
        let error = reply.json(status);
        assert_eq!(error["code"], code, "{method} {path}");
        assert_eq!(error["field"].as_str(), field, "{method} {path}: {error}");
        assert_eq!(error["requestId"], reply.header("x-request-id"));
        assert_eq!(reply.header("content-type"), "application/json");
        assert_eq!(reply.header("cache-control"), "no-store");
    }
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn access_tokens_reach_the_data_but_not_the_account(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    server.role("Ada", "administrator").await;
    let mut tokens = Vec::new();
    for scopes in [json!(["read"]), json!(["read", "write"])] {
        let input = json!({ "name": "MCP", "scopes": scopes, "expiresInDays": 30 });
        let created = server
            .at(Method::POST, "/api/auth/tokens", &ada.token, input)
            .await
            .json(201);
        tokens.push(text(&created["data"]["token"]));
    }
    let [read, write] = tokens.as_slice() else {
        unreachable!("two tokens")
    };
    let group = json!({ "name": "Trip" });

    assert_eq!(server.get("/me", read).await["data"]["id"], ada.id);
    let refused = server
        .call(Method::POST, "/groups", read, group.clone())
        .await;
    assert_eq!(refused.status, 403);
    server.post("/groups", write, group).await;

    let device = json!({ "endpoint": "https://push.example.com/1",
        "keys": { "p256dh": "", "auth": "" } });
    let requests = vec![
        (Method::GET, "/admin/signup".to_owned(), Value::Null),
        (Method::POST, "/me/push-subscriptions".to_owned(), device),
    ];
    server.refuses(write, (403, "FORBIDDEN"), requests).await;
    let copy = json!({ "name": "Copy", "scopes": ["read"], "expiresInDays": 30 });
    for (method, body) in [(Method::POST, copy), (Method::GET, Value::Null)] {
        let reply = server.at(method, "/api/auth/tokens", write, body).await;
        assert!(reply.status.is_client_error(), "{}", reply.text());
    }
    Ok(())
}
