use axum::http::header::{ACCEPT, HOST};
use axum::http::{HeaderValue, Method};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{Options, Reply, Server, TestResult, request, text};

async fn rpc(server: &Server, token: &str, method: &str, params: Value) -> Reply {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let mut request = request(Method::POST, "/mcp", token, body);
    let accept = HeaderValue::from_static("application/json, text/event-stream");
    request.headers_mut().insert(ACCEPT, accept);
    let host = HeaderValue::from_static("split.example.com");
    request.headers_mut().insert(HOST, host);
    server.send(request).await
}

/// Calls a tool. Answers its text and whether it is an error.
async fn tool(server: &Server, token: &str, name: &str, arguments: Value) -> (String, bool) {
    let params = json!({ "name": name, "arguments": arguments });
    let result = rpc(server, token, "tools/call", params).await.json(200)["result"].clone();
    let is_error = result["isError"].as_bool().unwrap_or_default();
    (text(&result["content"][0]["text"]), is_error)
}

async fn token(server: &Server, session: &str, scopes: &[&str]) -> String {
    let body = json!({ "name": "Assistant", "scopes": scopes, "expiresInDays": 30 });
    let made = server
        .at(Method::POST, "/api/auth/tokens", session, body)
        .await;
    text(&made.json(201)["data"]["token"])
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn assistants_act_as_whoever_sent_the_token(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    let flat = server.group(&ada, "Flat", &["Cy"]).await;
    let (full, reading) = (
        token(&server, &ada.token, &["read", "write"]).await,
        token(&server, &ada.token, &["read"]).await,
    );

    let hello = json!({
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": "test", "version": "1" },
    });
    let hello = rpc(&server, &full, "initialize", hello).await.json(200);
    assert_eq!(hello["result"]["serverInfo"]["name"], "fairshare");
    let tools = rpc(&server, &full, "tools/list", json!({})).await.json(200);
    assert_eq!(
        tools["result"]["tools"].as_array().expect("tools").len(),
        12
    );

    let dinner = json!({ "description": "Dinner", "amount": "60", "groupId": flat });
    let (refused, is_error) = tool(&server, &reading, "add_expense", dinner.clone()).await;
    assert!(is_error, "{refused}");
    let (added, is_error) = tool(&server, &full, "add_expense", dinner).await;
    assert!(!is_error, "{added}");
    assert!(
        added.contains("60.00 EUR paid by \"Ada\" (you), you lent 30.00 EUR"),
        "{added}"
    );

    for (name, arguments) in [
        ("get_overview", json!({})),
        ("list_groups", json!({})),
        ("get_group", json!({ "groupId": flat })),
        ("list_friends", json!({})),
        ("list_expenses", json!({ "query": "dinner" })),
        ("list_activity", json!({})),
        ("list_categories", json!({})),
    ] {
        let (text, is_error) = tool(&server, &reading, name, arguments).await;
        assert!(!is_error, "{name}: {text}");
    }
    let (seen, _) = tool(&server, &ben.token, "list_groups", json!({})).await;
    assert_eq!(seen, "No groups yet.");
    let (hidden, is_error) =
        tool(&server, &ben.token, "get_group", json!({ "groupId": flat })).await;
    assert!(is_error && !hidden.contains("Flat"), "{hidden}");
    let (stranger, is_error) = tool(&server, "wrong", "list_groups", json!({})).await;
    assert!(is_error && stranger.contains("Not signed in"), "{stranger}");
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn asks_for_a_token_and_limits_each_address(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let reply = rpc(&server, "", "tools/list", json!({})).await;
    assert_eq!(reply.header("www-authenticate"), "Bearer");
    assert_eq!(reply.json(401)["code"], "UNAUTHORIZED");
    for _ in 1..300 {
        assert_eq!(rpc(&server, "", "tools/list", json!({})).await.status, 401);
    }
    let reply = rpc(&server, "", "tools/list", json!({})).await;
    assert_eq!(reply.json(429)["code"], "RATE_LIMITED");
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn can_be_turned_off(pool: PgPool) -> TestResult {
    let options = Options {
        settings: vec![("MCP_ENABLED", "false")],
        ..Options::default()
    };
    let server = Server::with(pool, options).await;
    let reply = rpc(&server, "any", "tools/list", json!({})).await;
    assert_eq!(reply.json(404)["code"], "NOT_FOUND");
    Ok(())
}
