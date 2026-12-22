//! Friends and what is open with them.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use fairshare_contracts::{
    DetailsResponse, FriendDetailResponse, FriendGroup, FriendInvite, FriendResponse, Invitee,
    ListResponse,
};
use fairshare_core::domains::friend::{Friend, FriendDetail};
use fairshare_core::domains::person::PersonService;
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};
use crate::routes::views;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(get, remove))
}

/// Routes that can send someone an email.
pub fn social() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(add))
        .routes(routes!(invite))
}

/// Everyone the signed-in person shares money with.
#[utoipa::path(
    get, path = "/friends", tag = "friends", params(Page),
    responses((status = OK, body = ListResponse<FriendResponse>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<FriendResponse>>, HttpError> {
    let services = &state.services;
    let friends = services.friends.list(caller.person, page.open()).await?;
    Ok(Json(query::list(friends, |friend| {
        view(&services.people, &friend)
    })))
}

/// Adds a friend by email address, or by name alone.
#[utoipa::path(
    post, path = "/friends", tag = "friends", request_body = Invitee,
    responses((status = CREATED, body = DetailsResponse<FriendResponse>))
)]
pub async fn add(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<Invitee>,
) -> Result<(StatusCode, Json<DetailsResponse<FriendResponse>>), HttpError> {
    let services = &state.services;
    let email = input.email.unwrap_or_default();
    let name = input.name.unwrap_or_default();
    let friend = services.friends.add(caller.person, &email, &name).await?;
    let data = view(&services.people, &friend);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// A friend, with what is open in each group and outside of them.
#[utoipa::path(
    get, path = "/friends/{userId}", tag = "friends", params(("userId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<FriendDetailResponse>))
)]
pub async fn get(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<FriendDetailResponse>>, HttpError> {
    let services = &state.services;
    let detail = services.friends.get(caller.person, id).await?;
    Ok(Json(DetailsResponse {
        data: detail_view(&services.people, detail),
    }))
}

/// Gives a friend who is only a name an email address and invites them.
#[utoipa::path(
    patch, path = "/friends/{userId}", tag = "friends", params(("userId" = Uuid, Path)),
    request_body = FriendInvite,
    responses((status = OK, body = DetailsResponse<FriendDetailResponse>))
)]
pub async fn invite(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(input): JsonBody<FriendInvite>,
) -> Result<Json<DetailsResponse<FriendDetailResponse>>, HttpError> {
    let services = &state.services;
    let detail = services
        .friends
        .invite(caller.person, id, &input.email)
        .await?;
    Ok(Json(DetailsResponse {
        data: detail_view(&services.people, detail),
    }))
}

/// Ends a friendship. Everything between the two must be settled.
#[utoipa::path(
    delete, path = "/friends/{userId}", tag = "friends", params(("userId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn remove(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.friends.remove(caller.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn view(people: &PersonService, friend: &Friend) -> FriendResponse {
    FriendResponse {
        user: views::user(people, &friend.person),
        balances: views::balances(&friend.balances),
    }
}

fn detail_view(people: &PersonService, detail: FriendDetail) -> FriendDetailResponse {
    FriendDetailResponse {
        friend: view(people, &detail.friend),
        groups: detail
            .groups
            .into_iter()
            .map(|share| FriendGroup {
                group_id: share.group,
                group_name: share.name,
                balances: views::balances(&share.balances),
            })
            .collect(),
        non_group: views::balances(&detail.direct),
    }
}
