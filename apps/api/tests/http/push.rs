use std::sync::Arc;

use async_trait::async_trait;
use axum::http::Method;
use fairshare_core::domains::push::{Device, PushSender, SendError};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{Options, Person, Server, TestResult};

const DEVICES: &str = "/me/push-subscriptions";
const TEST: &str = "/me/push-subscriptions/test";

/// A push service that takes every message.
struct Accepting;

#[async_trait]
impl PushSender for Accepting {
    async fn send(&self, _: &Device, _: &[u8]) -> Result<(), SendError> {
        Ok(())
    }

    fn public_key(&self) -> &'static str {
        "test-key"
    }
}

async fn server(pool: PgPool) -> Server {
    let options = Options {
        push: Some(Arc::new(Accepting)),
        ..Options::default()
    };
    Server::with(pool, options).await
}

/// The key is the public one from RFC 8291, appendix A.
fn device(name: &str) -> Value {
    json!({
        "endpoint": format!("https://push.example.com/{name}"),
        "keys": {
            "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "auth": "BTBZMqHH6r4Tts7J_aSIgg",
        },
    })
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn signing_out_forgets_the_device(pool: PgPool) -> TestResult {
    let server = server(pool).await;
    let laptop = server.person("Ada").await;
    let phone = Person {
        token: server.session("ada@example.com").await,
        id: laptop.id.clone(),
    };
    for (person, name) in [(&laptop, "laptop"), (&phone, "phone")] {
        let saved = server.post(DEVICES, &person.token, device(name)).await;
        assert_eq!(saved["data"]["label"], "Device");
    }
    let known = server
        .call(Method::POST, DEVICES, &phone.token, device("phone"))
        .await;
    assert_eq!(known.status, 200);

    let out = server
        .at(Method::POST, "/api/auth/logout", &laptop.token, Value::Null)
        .await;
    assert!(out.status.is_success(), "{}", out.text());
    let left = server.get(DEVICES, &phone.token).await;
    assert_eq!(left["total"], 1);
    assert_eq!(
        left["items"][0]["endpoint"],
        "https://push.example.com/phone"
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "requires a disposable PostgreSQL service with database creation privileges"]
async fn registering_and_testing_have_limits(pool: PgPool) -> TestResult {
    let server = server(pool).await;
    let ada = server.person("Ada").await;
    let ben = server.person("Ben").await;
    for _ in 0..20 {
        let reply = server
            .call(Method::POST, DEVICES, &ada.token, device("one"))
            .await;
        assert!(reply.status.is_success(), "{}", reply.text());
    }
    for _ in 0..5 {
        let report = server
            .call(Method::POST, TEST, &ada.token, Value::Null)
            .await;
        assert_eq!(report.json(200)["data"]["sent"], 1);
    }
    let requests = vec![
        (Method::POST, DEVICES.to_owned(), device("two")),
        (Method::POST, TEST.to_owned(), Value::Null),
    ];
    server
        .refuses(&ada.token, (429, "RATE_LIMITED"), requests)
        .await;
    server.post(DEVICES, &ben.token, device("ben")).await;
    let tested = server
        .call(Method::POST, TEST, &ben.token, Value::Null)
        .await;
    tested.json(200);
    Ok(())
}
