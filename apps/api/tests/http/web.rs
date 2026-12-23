use std::path::PathBuf;

use axum::http::Method;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::support::{Options, Server, TestResult};

fn build() -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("fairshare-web-{}", Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("web/fonts"))?;
    std::fs::write(dir.join("secret.txt"), "outside")?;
    std::fs::write(dir.join("web/index.html"), "<title>Fairshare</title>")?;
    std::fs::write(dir.join("web/main.dart.js"), "start()")?;
    std::fs::write(dir.join("web/fonts/sans.woff2"), "font")?;
    Ok(dir)
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn serves_the_web_app_next_to_the_api(pool: PgPool) -> TestResult {
    let dir = build()?;
    let web = dir.join("web").to_str().expect("path").to_owned();
    let options = Options {
        settings: vec![
            ("WEB_DIR", web.leak()),
            ("BASE_URL", "https://split.example.com"),
        ],
        ..Options::default()
    };
    let server = Server::with(pool, options).await;
    let index = "<title>Fairshare</title>";
    for (path, status, body, cache) in [
        ("/", 200, index, "no-cache"),
        ("/groups/123", 200, index, "no-cache"),
        ("/fonts/", 200, index, "no-cache"),
        ("/main.dart.js", 200, "start()", "no-cache"),
        ("/fonts/sans.woff2", 200, "font", "public, max-age=604800"),
        ("/fonts/gone.woff2", 404, "NOT_FOUND", "no-store"),
        ("/../secret.txt", 404, "NOT_FOUND", "no-store"),
        ("/%2e%2e/secret.txt", 404, "NOT_FOUND", "no-store"),
        ("/..%2fsecret.txt", 404, "NOT_FOUND", "no-store"),
        ("/api/nothing", 404, "NOT_FOUND", "no-store"),
        ("/api/v1/nothing", 404, "NOT_FOUND", "no-store"),
    ] {
        let reply = server.at(Method::GET, path, "", Value::Null).await;
        assert_eq!(reply.status, status, "{path}: {}", reply.text());
        assert!(reply.text().contains(body), "{path}: {}", reply.text());
        assert_eq!(reply.header("cache-control"), cache, "{path}");
        assert_eq!(reply.header("x-content-type-options"), "nosniff");
        let policy = reply.header("content-security-policy");
        assert_eq!(
            policy.contains("'wasm-unsafe-eval'"),
            status == 200,
            "{path}"
        );
        assert!(!policy.contains(" http:"), "{policy}");
        // The app reads a chosen picture or backup through a blob address.
        assert_eq!(
            policy.contains("connect-src 'self' blob:"),
            status == 200,
            "{policy}"
        );
    }
    let written = server.at(Method::POST, "/groups", "", Value::Null).await;
    assert_eq!(written.status, 404);
    let health = server
        .at(Method::GET, "/health/ready", "", Value::Null)
        .await;
    assert_eq!(health.status, 200);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn a_server_without_the_web_app_says_what_it_is(pool: PgPool) -> TestResult {
    let server = Server::new(pool).await;
    let root = server.at(Method::GET, "/", "", Value::Null).await;
    assert_eq!(root.status, 200);
    let config = server
        .at(Method::GET, "/api/v1/config", "", Value::Null)
        .await;
    let data = config.json(200)["data"].clone();
    assert_eq!(data["aiEnabled"], false);
    assert_eq!(data["pushEnabled"], false);
    assert_eq!(config.header("cache-control"), "public, max-age=300");
    Ok(())
}
