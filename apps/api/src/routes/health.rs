//! Health routes: API info, liveness, and readiness (database connectivity).

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use fairshare_contracts::{HealthResponse, ReadyResponse, RootResponse};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(health))
        .routes(routes!(ready))
}

/// `/` while the server has no web app to show there.
pub fn root_router() -> Router<AppState> {
    Router::new().route("/", get(root))
}

pub async fn root() -> Json<RootResponse> {
    Json(RootResponse {
        status: "ok".to_owned(),
    })
}

#[utoipa::path(
    get,
    path = "/health",
    tag = "health",
    responses((status = OK, description = "Liveness check", body = HealthResponse))
)]
pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "healthy".to_owned(),
    })
}

#[utoipa::path(
    get,
    path = "/health/ready",
    tag = "health",
    responses(
        (status = OK, description = "Readiness check: database connectivity", body = ReadyResponse),
        (status = SERVICE_UNAVAILABLE, description = "Service unavailable", body = ReadyResponse)
    )
)]
pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<ReadyResponse>) {
    if fairshare_database::ping(&state.db).await {
        let body = ReadyResponse {
            status: "healthy".to_owned(),
            database: "up".to_owned(),
        };
        (StatusCode::OK, Json(body))
    } else {
        let body = ReadyResponse {
            status: "unhealthy".to_owned(),
            database: "down".to_owned(),
        };
        (StatusCode::SERVICE_UNAVAILABLE, Json(body))
    }
}
