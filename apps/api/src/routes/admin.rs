//! Who may join this server. Accounts and roles are RSAuth's `/api/admin/users`.

use axum::Json;
use axum::extract::State;
use fairshare_contracts::{
    DetailsResponse, JoinRequestResponse, ListResponse, SignupSettingsInput, SignupSettingsResponse,
};
use fairshare_core::domains::signup::{JoinRequest, Policy, Settings, Status};
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};
use crate::routes::views::stamp;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(settings, change_settings))
        .routes(routes!(requests))
        .routes(routes!(approve))
        .routes(routes!(decline))
}

/// Who may join.
#[utoipa::path(
    get, path = "/admin/signup", tag = "admin",
    responses((status = OK, body = DetailsResponse<SignupSettingsResponse>))
)]
pub async fn settings(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<Json<DetailsResponse<SignupSettingsResponse>>, HttpError> {
    let settings = state.services.signup.settings(caller.staff()).await?;
    Ok(Json(DetailsResponse {
        data: settings_view(settings),
    }))
}

/// Changes who may join. Administrators only.
#[utoipa::path(
    put, path = "/admin/signup", tag = "admin", request_body = SignupSettingsInput,
    responses((status = OK, body = DetailsResponse<SignupSettingsResponse>))
)]
pub async fn change_settings(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<SignupSettingsInput>,
) -> Result<Json<DetailsResponse<SignupSettingsResponse>>, HttpError> {
    let allowed = input.allowed.iter().map(String::as_str);
    let policy = Policy::new(input.mode.parse()?, allowed)?;
    let signup = &state.services.signup;
    let settings = signup.change_settings(caller.staff(), policy).await?;
    Ok(Json(DetailsResponse {
        data: settings_view(settings),
    }))
}

#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RequestQuery {
    /// `pending` (the default), `approved` or `declined`.
    status: Option<String>,
}

/// People who asked to join.
#[utoipa::path(
    get, path = "/admin/requests", tag = "admin", params(RequestQuery, Page),
    responses((status = OK, body = ListResponse<JoinRequestResponse>))
)]
pub async fn requests(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(filter): QueryParams<RequestQuery>,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<JoinRequestResponse>>, HttpError> {
    let status = match filter.status {
        Some(status) => status.parse()?,
        None => Status::Pending,
    };
    let requests = state
        .services
        .signup
        .requests(caller.staff(), status, page.bounded())
        .await?;
    Ok(Json(query::list(requests, request_view)))
}

/// Lets someone in.
#[utoipa::path(
    post, path = "/admin/requests/{requestId}/approve", tag = "admin",
    params(("requestId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<JoinRequestResponse>))
)]
pub async fn approve(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<JoinRequestResponse>>, HttpError> {
    let request = state.services.signup.approve(caller.staff(), id).await?;
    Ok(Json(DetailsResponse {
        data: request_view(request),
    }))
}

/// Turns someone away. Approving them later still works.
#[utoipa::path(
    post, path = "/admin/requests/{requestId}/decline", tag = "admin",
    params(("requestId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<JoinRequestResponse>))
)]
pub async fn decline(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<JoinRequestResponse>>, HttpError> {
    let request = state.services.signup.decline(caller.staff(), id).await?;
    Ok(Json(DetailsResponse {
        data: request_view(request),
    }))
}

fn settings_view(settings: Settings) -> SignupSettingsResponse {
    SignupSettingsResponse {
        mode: settings.policy.mode.as_str().to_owned(),
        allowed: settings.policy.allowed,
        updated_at: settings.updated.map(|(time, _)| stamp(time)),
    }
}

fn request_view(request: JoinRequest) -> JoinRequestResponse {
    JoinRequestResponse {
        id: request.id,
        email: request.email,
        name: request.name,
        status: request.status.as_str().to_owned(),
        requested_at: stamp(request.requested_at),
        decided_at: request.decided.map(|(time, _)| stamp(time)),
    }
}
