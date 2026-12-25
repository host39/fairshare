//! Route modules. Each exposes routers with its OpenAPI-documented handlers; they are mounted
//! here, behind the guards and limits they need.

pub mod account;
pub mod activity;
pub mod admin;
pub mod categories;
#[cfg(feature = "docs")]
pub mod docs;
pub mod encryption;
pub mod expenses;
pub mod export;
pub mod friends;
pub mod groups;
pub mod health;
pub mod invites;
pub mod join;
pub mod mcp;
pub mod push;
pub mod query;
pub mod receipts;
pub mod reminders;
pub mod sealed;
pub mod stats;
pub mod system;
pub mod transfer;
pub mod views;
pub mod web;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};
use fairshare_contracts::ErrorResponse;
use fairshare_middleware::{
    Gate, Limiter, REQUEST_TIMEOUT, admit, authenticate, bound, deadline, limit, readable_only,
    sessions_only,
};
use tokio::sync::Semaphore;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use crate::config::AppState;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// For AI, imports and uploads: the AI provider alone may take three minutes.
const SLOW_TIMEOUT: Duration = Duration::from_secs(200);

const MAX_BODY: usize = 1 << 20;

/// AI requests at once. Each holds a picture in memory.
const AI_SLOTS: usize = 8;

/// What one person may do.
const IMPORTS_PER_HOUR: u32 = 10;
const UPLOADS_PER_HOUR: u32 = 60;
const SOCIAL_PER_MINUTE: u32 = 20;
const DEVICES_PER_MINUTE: u32 = 20;
const PUSH_TESTS_PER_MINUTE: u32 = 5;
const WRITES_PER_MINUTE: u32 = 300;
/// Encrypting or decrypting an account sends everything it holds.
const SYNCS_PER_MINUTE: u32 = 600;
const FILES_PER_HOUR: u32 = 3000;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Fairshare API",
        version = "0.0.0",
        description = "Shared expenses. Sign-in, sessions, access tokens and accounts are RSAuth's, under /api/auth and /api/admin/users."
    ),
    tags(
        (name = "health", description = "Liveness and readiness checks"),
        (name = "system", description = "What an app needs before anyone signs in"),
        (name = "account", description = "The signed-in person"),
        (name = "friends", description = "Friends and reminders"),
        (name = "groups", description = "Groups, members and balances"),
        (name = "invites", description = "Links into a group"),
        (name = "expenses", description = "Expenses, payments and comments"),
        (name = "categories", description = "Custom categories"),
        (name = "activity", description = "What happened lately"),
        (name = "stats", description = "Spending over time"),
        (name = "receipts", description = "Receipt pictures and AI drafts"),
        (name = "push", description = "Devices that get notifications"),
        (name = "encryption", description = "Encrypted accounts, their records and groups"),
        (name = "admin", description = "Who may join")
    ),
    components(schemas(ErrorResponse))
)]
pub struct ApiDoc;

/// Every documented route, collected into one router plus the OpenAPI document:
///
/// - `/health`, `/health/ready`, `/api/v1/config`, `/api/v1/invites/{token}`: public
/// - `/api/auth/*`, `/api/admin/users`: RSAuth's own routes and guards
/// - `/api/v1/join`: signed in, also while the account waits for approval
/// - `/api/v1/*`: signed in, with a session or an access token
/// - `/api/v1/admin/*`, devices and encryption: signed in with a session
pub fn router(gate: Gate, state: &AppState) -> OpenApiRouter<AppState> {
    let auth = gate.auth.router();
    let quick = || from_fn_with_state(REQUEST_TIMEOUT, deadline);
    let join = join::router().layer(from_fn_with_state(gate.clone(), admit));
    // The guard reads the body, so the size limit and the deadline are layers outside it.
    let guard = || from_fn_with_state(gate.clone(), authenticate);
    let records = per_person(sealed::router(), SYNCS_PER_MINUTE, MINUTE)
        .layer(from_fn(sessions_only))
        .layer(guard())
        .layer(DefaultBodyLimit::max(sealed::MAX_BODY));
    let slow = slow(state.config.ai_rate_limit)
        .layer(guard())
        .layer(DefaultBodyLimit::max(transfer::MAX_BODY))
        .layer(from_fn_with_state(SLOW_TIMEOUT, deadline));
    let signed_in = signed_in()
        .layer(guard())
        .merge(records)
        .layer(quick())
        .merge(slow);
    let public = system::router()
        .merge(invites::public(state.address.clone()))
        .merge(join)
        .layer(quick());

    // utoipa fills `info.license` from the workspace `license` in Cargo.toml.
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(health::router().layer(quick()))
        .nest("/api", auth.layer(quick()))
        .nest(
            "/api/v1",
            public
                .merge(signed_in)
                .layer(DefaultBodyLimit::max(MAX_BODY)),
        )
}

fn signed_in() -> OpenApiRouter<AppState> {
    let social = friends::social()
        .merge(groups::social())
        .merge(reminders::social());
    let devices = push::router()
        .merge(per_person(push::registration(), DEVICES_PER_MINUTE, MINUTE))
        .merge(per_person(push::testing(), PUSH_TESTS_PER_MINUTE, MINUTE))
        .merge(admin::router())
        .layer(from_fn(sessions_only));
    let readable = activity::router()
        .merge(categories::router())
        .merge(expenses::router())
        .merge(export::router())
        .merge(friends::router())
        .merge(groups::router())
        .merge(invites::router())
        .merge(receipts::router())
        .merge(stats::router())
        .merge(per_person(social, SOCIAL_PER_MINUTE, MINUTE))
        .merge(per_person(expenses::writes(), WRITES_PER_MINUTE, MINUTE))
        .layer(from_fn(readable_only));
    let encrypted = encryption::router()
        .merge(per_person(sealed::social(), SOCIAL_PER_MINUTE, MINUTE))
        .layer(from_fn(sessions_only));
    account::router()
        .merge(readable)
        .merge(encrypted)
        .merge(devices)
}

/// Routes that may take longer than others and accept larger bodies.
fn slow(ai_per_hour: u32) -> OpenApiRouter<AppState> {
    let slots = Arc::new(Semaphore::new(AI_SLOTS));
    let assisted = receipts::assisted().layer(from_fn_with_state(slots, bound));
    let files = sealed::files().merge(encryption::receipts());
    let encrypted = per_person(files, FILES_PER_HOUR, HOUR)
        .merge(per_person(encryption::switch(), IMPORTS_PER_HOUR, HOUR))
        .layer(from_fn(sessions_only));
    per_person(assisted, ai_per_hour, HOUR)
        .merge(per_person(receipts::uploads(), UPLOADS_PER_HOUR, HOUR))
        .merge(per_person(transfer::router(), IMPORTS_PER_HOUR, HOUR))
        .layer(from_fn(readable_only))
        .merge(encrypted)
}

fn per_person(
    router: OpenApiRouter<AppState>,
    requests: u32,
    window: Duration,
) -> OpenApiRouter<AppState> {
    let limiter = Limiter::<Uuid>::new(requests, window);
    router.layer(from_fn_with_state(limiter, limit))
}
