use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use fairshare_api::config::{Adapters, Services, auth_vars};
use fairshare_api::{AppConfig, AppDependencies, create_app};
use fairshare_core::domains::push::PushSender;
use fairshare_core::ports::assistant::Assistant;
use fairshare_core::ports::clock::Clock;
use fairshare_core::ports::notifier::{Notification, Notifier};
use fairshare_core::{BoxError, Runtime};
use fairshare_database::operations::migrate::prepare;
use fairshare_database::{Env, SqlxBlobStore, SqlxStore};
use fairshare_middleware::{AuthAccounts, AuthVaults};
use http_body_util::BodyExt;
use jiff::{SignedDuration, Timestamp};
use rsauth::testing::FakeMailer;
use rsauth::{AuthConfig, RsAuth};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

pub type TestResult = Result<(), BoxError>;

pub const V1: &str = "/api/v1";

const SETTINGS: [(&str, &str); 11] = [
    ("ENVIRONMENT", "local"),
    ("DB_HOST", "localhost"),
    ("DB_PORT", "5432"),
    ("DB_NAME", "unused"),
    ("DB_USER", "unused"),
    ("DB_PASSWORD", "unused"),
    ("SIGNUP_MODE", "open"),
    ("PUSH_ALLOW_PRIVATE", "true"),
    ("AUTH_TRUSTED_PROXIES", "127.0.0.1"),
    (
        "AUTH_ENCRYPTION_KEY",
        "vkhHh_Dasa0jJke_3BRjzNYkFvaJCAHeKFi_50a2nzY",
    ),
    (
        "AUTH_EMAIL_SECRET",
        "8d6d28371538e140cc6d3ccf38244dddb87e639ebdf60bf9b57fe2c7dd5ed87e",
    ),
];

/// Real time plus what a test adds.
#[derive(Default)]
pub struct Hands(Mutex<SignedDuration>);

impl Hands {
    pub fn advance(&self, by: SignedDuration) {
        *self.0.lock().expect("clock") += by;
    }
}

impl Clock for Hands {
    fn now(&self) -> Timestamp {
        Timestamp::now() + *self.0.lock().expect("clock")
    }
}

struct Silent;

#[async_trait]
impl Notifier for Silent {
    async fn notify(&self, _: Vec<Notification>) {}
}

#[derive(Default)]
pub struct Options {
    pub settings: Vec<(&'static str, &'static str)>,
    pub assistant: Option<Arc<dyn Assistant>>,
    pub push: Option<Arc<dyn PushSender>>,
}

pub struct Server {
    pub pool: PgPool,
    pub clock: Arc<Hands>,
    app: Router,
    mails: Arc<FakeMailer>,
    clients: AtomicU32,
}

/// Someone who signed in and joined.
pub struct Person {
    pub id: String,
    pub token: String,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}

impl Server {
    pub async fn new(pool: PgPool) -> Self {
        Self::with(pool, Options::default()).await
    }

    pub async fn with(pool: PgPool, options: Options) -> Self {
        prepare(&pool, true).await.expect("migrations");
        let env: Env = SETTINGS
            .iter()
            .chain(&options.settings)
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let config = AppConfig::parse(&env).expect("settings");
        let vars = auth_vars(&env, &config.app_name, &config.base_url);
        let mails = Arc::new(FakeMailer::new());
        let auth = RsAuth::builder()
            .pool(pool.clone())
            .config(AuthConfig::parse(&vars).expect("sign-in settings"))
            .mailer(mails.clone())
            .build()
            .await
            .expect("sign-in");
        let clock = Arc::new(Hands::default());
        let runtime = Runtime {
            store: Arc::new(SqlxStore::new(pool.clone())),
            notifier: Arc::new(Silent),
            clock: clock.clone(),
            app_name: config.app_name.as_str().into(),
            base_url: config.public_url().into(),
        };
        let accounts = Arc::new(AuthAccounts::new(auth.clone()));
        let adapters = Adapters {
            accounts: accounts.clone(),
            blobs: Arc::new(SqlxBlobStore::new(pool.clone())),
            assistant: options.assistant,
            rates: None,
            push: options.push,
            vaults: Arc::new(AuthVaults::new(auth.clone())),
        };
        let services = Services::new(&config, &runtime, adapters);
        let app = create_app(AppDependencies {
            config,
            db: pool.clone(),
            auth,
            accounts,
            services,
        });
        Self {
            pool,
            clock,
            app,
            mails,
            clients: AtomicU32::new(0),
        }
    }

    pub async fn send(&self, mut request: Request<Body>) -> Reply {
        let peer = SocketAddr::from(([127, 0, 0, 1], 40_000));
        request.extensions_mut().insert(ConnectInfo(peer));
        let response = self.app.clone().oneshot(request).await.expect("response");
        let (parts, body) = response.into_parts();
        Reply {
            status: parts.status,
            headers: parts.headers,
            bytes: body.collect().await.expect("body").to_bytes().into(),
        }
    }

    /// Calls a path below `/api/v1`.
    pub async fn call(&self, method: Method, path: &str, token: &str, body: Value) -> Reply {
        self.at(method, &format!("{V1}{path}"), token, body).await
    }

    /// Calls a path from the root. An empty token and a null body are left out.
    pub async fn at(&self, method: Method, path: &str, token: &str, body: Value) -> Reply {
        self.send(request(method, path, token, body)).await
    }

    pub async fn get(&self, path: &str, token: &str) -> Value {
        self.call(Method::GET, path, token, Value::Null)
            .await
            .json(200)
    }

    pub async fn post(&self, path: &str, token: &str, body: Value) -> Value {
        self.call(Method::POST, path, token, body).await.json(201)
    }

    /// Signs in by email, as an account that has not joined. Everyone comes from an address of
    /// their own, so sign-ins do not use up each other's limit.
    pub async fn session(&self, email: &str) -> String {
        let client = self.clients.fetch_add(1, Ordering::Relaxed) + 1;
        let before = self.mails.sent().len();
        let start = json!({ "email": email });
        let start = self.auth("/api/auth/email/start", client, start).await;
        assert!(start.status.is_success(), "{}", start.text());
        // RSAuth answers before it sends, so nobody can tell by the time whether an account exists.
        for _ in 0..500 {
            if self.mails.sent().len() > before {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let mail = self.mails.last(email).expect("a mail");
        let link = json!({ "token": FakeMailer::token(&mail) });
        let session = self.auth("/api/auth/email/verify", client, link).await;
        let session = session.json(200);
        session["data"]["token"].as_str().expect("token").to_owned()
    }

    async fn auth(&self, path: &str, client: u32, body: Value) -> Reply {
        let mut request = request(Method::POST, path, "", body);
        let address = format!("198.51.100.{client}").parse().expect("address");
        request.headers_mut().insert("x-forwarded-for", address);
        self.send(request).await
    }

    /// Signs in as `<name>@example.com` and joins.
    pub async fn person(&self, name: &str) -> Person {
        let token = self.session(&address(name)).await;
        let joined = self.call(Method::POST, "/join", &token, Value::Null).await;
        let joined = joined.json(200);
        assert_eq!(joined["data"]["status"], "joined", "{joined}");
        assert_eq!(joined["data"]["me"]["email"], address(name));
        let named = self
            .call(Method::PATCH, "/me", &token, json!({ "name": name }))
            .await
            .json(200);
        Person {
            id: named["data"]["id"].as_str().expect("id").to_owned(),
            token,
        }
    }

    pub async fn role(&self, name: &str, role: &str) {
        sqlx::query("UPDATE auth.users SET role = $1 WHERE email = $2")
            .bind(role)
            .bind(address(name))
            .execute(&self.pool)
            .await
            .expect("role");
    }

    /// A group in euros. Answers its id.
    pub async fn group(&self, creator: &Person, name: &str, members: &[&str]) -> String {
        let members: Vec<Value> = members
            .iter()
            .map(|name| json!({ "email": address(name) }))
            .collect();
        let group = json!({ "name": name, "defaultCurrency": "EUR", "members": members });
        let group = self.post("/groups", &creator.token, group).await;
        assert_eq!(
            group["data"]["members"].as_array().expect("members").len(),
            members.len() + 1
        );
        text(&group["data"]["id"])
    }

    /// Books what `payer` paid for `people` in equal parts.
    pub async fn expense(&self, group: &str, total: i64, payer: &Person, people: &[&str]) -> Value {
        let input = expense(Some(group), total, &payer.id, people);
        self.post("/expenses", &payer.token, input).await["data"].clone()
    }

    pub async fn upload(&self, token: &str, field: &str, data: &[u8]) -> Reply {
        const LINE: &str = "picture-boundary";
        let mut body = format!(
            "--{LINE}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"r\"\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(format!("\r\n--{LINE}--\r\n").as_bytes());
        let request = Request::post(format!("{V1}/receipts"))
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={LINE}"),
            )
            .body(Body::from(body));
        self.send(request.expect("request")).await
    }

    /// Checks that every request is refused with `status` and `code`.
    pub async fn refuses(
        &self,
        token: &str,
        (status, code): (u16, &str),
        requests: Vec<(Method, String, Value)>,
    ) {
        for (method, path, body) in requests {
            let name = format!("{method} {path}");
            let reply = self.call(method, &path, token, body).await;
            assert_eq!(reply.status, status, "{name}: {}", reply.text());
            let error = reply.json(status);
            assert_eq!(error["code"], code, "{name}");
            assert_eq!(
                error["requestId"],
                reply.headers["x-request-id"].to_str().expect("id")
            );
        }
    }
}

impl Reply {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    /// The body, after checking the status.
    pub fn json(&self, status: u16) -> Value {
        assert_eq!(self.status, status, "{}", self.text());
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }
}

fn address(name: &str) -> String {
    format!("{}@example.com", name.to_lowercase())
}

pub fn request(method: Method, path: &str, token: &str, body: Value) -> Request<Body> {
    let mut request = Request::builder().method(method).uri(path);
    if !token.is_empty() {
        request = request.header(AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = if body.is_null() {
        Body::empty()
    } else {
        request = request.header(CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    };
    request.body(body).expect("request")
}

pub fn expense(group: Option<&str>, total: i64, payer: &str, people: &[&str]) -> Value {
    let splits: Vec<Value> = people.iter().map(|id| json!({ "userId": id })).collect();
    json!({
        "groupId": group,
        "description": "Groceries",
        "currency": "EUR",
        "total": total,
        "payers": [{ "userId": payer, "amount": total }],
        "splits": splits,
    })
}

pub fn text(value: &Value) -> String {
    value.as_str().expect("text").to_owned()
}

/// The smallest picture an upload accepts.
pub const PIXEL: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x3a, 0x7e, 0x9b,
    0x55, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x01, 0x48, 0xaf, 0xa4, 0x71, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];
