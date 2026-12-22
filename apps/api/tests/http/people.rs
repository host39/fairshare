use axum::http::Method;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{Options, Server, TestResult, text};

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn an_account_waits_until_an_administrator_lets_it_in(pool: PgPool) -> TestResult {
    let options = Options {
        settings: vec![("SIGNUP_MODE", "approval")],
        ..Options::default()
    };
    let server = Server::with(pool, options).await;
    let admin = server.session("ada@example.com").await;
    sqlx::query("UPDATE auth.users SET pending_since = NULL, role = 'administrator'")
        .execute(&server.pool)
        .await?;
    let joined = server
        .call(Method::POST, "/join", &admin, Value::Null)
        .await;
    assert_eq!(joined.json(200)["data"]["status"], "joined");

    let ben = server.session("ben@example.com").await;
    server
        .refuses(
            &ben,
            (403, "ACCOUNT_PENDING"),
            vec![(Method::GET, "/me".to_owned(), Value::Null)],
        )
        .await;
    for _ in 0..2 {
        let asked = server.call(Method::POST, "/join", &ben, Value::Null).await;
        assert_eq!(asked.json(200)["data"]["status"], "waiting");
    }
    let requests = server.get("/admin/requests", &admin).await;
    assert_eq!(requests["total"], 1);
    assert_eq!(requests["items"][0]["email"], "ben@example.com");
    let path = format!(
        "/admin/requests/{}/approve",
        text(&requests["items"][0]["id"])
    );
    server
        .call(Method::POST, &path, &admin, Value::Null)
        .await
        .json(200);

    let joined = server.call(Method::POST, "/join", &ben, Value::Null).await;
    assert_eq!(joined.json(200)["data"]["status"], "joined");
    server.get("/me", &ben).await;
    server
        .refuses(
            &ben,
            (403, "FORBIDDEN"),
            vec![(Method::GET, "/admin/requests".to_owned(), Value::Null)],
        )
        .await;

    let closed = json!({ "mode": "open", "allowed": ["example.com"] });
    let saved = server
        .call(Method::PUT, "/admin/signup", &admin, closed)
        .await;
    assert_eq!(saved.json(200)["data"]["mode"], "open");
    assert_eq!(
        server.get("/config", "").await["data"]["signupMode"],
        "open"
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn an_invite_link_lets_someone_in(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let group = server.group(&ada, "Flat", &[]).await;
    let closed = json!({ "mode": "invite", "allowed": [] });
    server.role("Ada", "administrator").await;
    server
        .call(Method::PUT, "/admin/signup", &ada.token, closed)
        .await
        .json(200);
    let invite = server
        .post(&format!("/groups/{group}/invites"), &ada.token, Value::Null)
        .await;
    let token = text(&invite["data"]["token"]);
    let preview = server.get(&format!("/invites/{token}"), "").await;
    assert_eq!(preview["data"]["groupName"], "Flat");

    let ben = server.session("ben@example.com").await;
    let alone = server.call(Method::POST, "/join", &ben, Value::Null).await;
    assert_eq!(alone.json(403)["code"], "FORBIDDEN");
    // The refused account is gone, so its address can sign in again.
    let ben = server.session("ben@example.com").await;
    let invited = json!({ "invite": token });
    let invited = server.call(Method::POST, "/join", &ben, invited).await;
    assert_eq!(invited.json(200)["data"]["status"], "joined");
    let accept = format!("/invites/{token}/accept");
    server
        .call(Method::POST, &accept, &ben, Value::Null)
        .await
        .json(200);
    server.get(&format!("/groups/{group}"), &ben).await;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn adding_someone_reveals_nothing_about_their_account(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    server.person("Ben").await;
    server.person("Cy").await;
    let mal = server.person("Mal").await;
    sqlx::query("UPDATE auth.users SET disabled_at = now() WHERE email = 'ben@example.com'")
        .execute(&server.pool)
        .await?;
    let added = server
        .post(
            "/friends",
            &mal.token,
            json!({ "email": "ben@example.com" }),
        )
        .await;
    assert_eq!(added["data"]["user"]["status"], "active");

    let sam = server
        .post("/friends", &mal.token, json!({ "name": "Sam" }))
        .await;
    let path = format!("/friends/{}", text(&sam["data"]["user"]["id"]));
    let taken = json!({ "email": "cy@example.com" });
    let error = server
        .call(Method::PATCH, &path, &mal.token, taken)
        .await
        .json(409);
    let message = error["error"].as_str().expect("message");
    assert!(
        !message.contains("Cy") && message.contains("cannot be moved"),
        "{message}"
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn preferences_are_kept(pool: PgPool) -> TestResult {
    let options = Options {
        settings: vec![("GRAVATAR", "off")],
        ..Options::default()
    };
    let server = Server::with(pool, options).await;
    let ada = server.person("Ada").await;
    let quiet = json!({ "notifications": { "approvals": false } });
    server
        .call(Method::PATCH, "/me", &ada.token, quiet)
        .await
        .json(200);
    let me = server.get("/me", &ada.token).await["data"].clone();
    assert_eq!(me["notifications"]["approvals"], false);
    assert_eq!(me["notifications"]["push"]["approvals"], true);

    let picture = json!({ "gravatar": true });
    let refused = server.call(Method::PATCH, "/me", &ada.token, picture).await;
    assert_eq!(refused.status.as_u16() / 100, 4);
    assert_eq!(refused.json(refused.status.as_u16())["field"], "gravatar");
    Ok(())
}
