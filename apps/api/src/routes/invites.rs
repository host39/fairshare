//! Links that let someone into a group.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use fairshare_contracts::{
    DetailsResponse, GroupResponse, InvitePreview, InviteResponse, ListResponse,
};
use fairshare_core::domains::invite::Invite;
use fairshare_middleware::{Caller, ClientAddress, HttpError, Limiter, PathParams, QueryParams};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};
use crate::routes::views::stamp;
use crate::routes::{MINUTE, groups};

/// Previews per address and minute. A token cannot be guessed; this only bounds the load.
const PREVIEWS: u32 = 30;

type Previews = (Arc<Limiter<std::net::IpAddr>>, ClientAddress);

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(revoke))
        .routes(routes!(accept))
}

/// The preview people see before they sign in.
pub fn public(address: ClientAddress) -> OpenApiRouter<AppState> {
    let previews: Previews = (Limiter::new(PREVIEWS, MINUTE), address);
    OpenApiRouter::new()
        .routes(routes!(preview))
        .layer(from_fn_with_state(previews, limit_previews))
}

async fn limit_previews(
    State((limiter, address)): State<Previews>,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    limiter.check(address.key(request.extensions(), request.headers()))?;
    Ok(next.run(request).await)
}

/// A group's links that still work. Their tokens are not kept, so only a new link shows its own.
#[utoipa::path(
    get, path = "/groups/{groupId}/invites", tag = "invites",
    params(("groupId" = Uuid, Path), Page),
    responses((status = OK, body = ListResponse<InviteResponse>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(group): PathParams<Uuid>,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<InviteResponse>>, HttpError> {
    let invites = state
        .services
        .invites
        .list(caller.person, group, page.open())
        .await?;
    Ok(Json(query::list(invites, |invite| view(&invite))))
}

/// A new link, good for 14 days.
#[utoipa::path(
    post, path = "/groups/{groupId}/invites", tag = "invites", params(("groupId" = Uuid, Path)),
    responses((status = CREATED, body = DetailsResponse<InviteResponse>))
)]
pub async fn create(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(group): PathParams<Uuid>,
) -> Result<(StatusCode, Json<DetailsResponse<InviteResponse>>), HttpError> {
    let issued = state.services.invites.create(caller.person, group).await?;
    let data = InviteResponse {
        token: Some(issued.token),
        url: Some(issued.url),
        ..view(&issued.invite)
    };
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// Ends a link.
#[utoipa::path(
    delete, path = "/groups/{groupId}/invites/{inviteId}", tag = "invites",
    params(("groupId" = Uuid, Path), ("inviteId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn revoke(
    State(state): State<AppState>,
    caller: Caller,
    PathParams((group, id)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    state
        .services
        .invites
        .revoke(caller.person, group, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What a link leads to, without signing in.
#[utoipa::path(
    get, path = "/invites/{token}", tag = "invites", params(("token" = String, Path)),
    responses((status = OK, body = DetailsResponse<InvitePreview>))
)]
pub async fn preview(
    State(state): State<AppState>,
    PathParams(token): PathParams<String>,
) -> Result<Json<DetailsResponse<InvitePreview>>, HttpError> {
    let preview = state.services.invites.preview(&token).await?;
    let group = preview.group;
    Ok(Json(DetailsResponse {
        data: InvitePreview {
            member_count: u32::try_from(group.members.len()).unwrap_or(u32::MAX),
            group_name: group.name,
            emoji: group.emoji,
            color: group.color,
            invited_by: preview.inviter,
        },
    }))
}

/// Joins the group a link leads to.
#[utoipa::path(
    post, path = "/invites/{token}/accept", tag = "invites", params(("token" = String, Path)),
    responses((status = OK, body = DetailsResponse<GroupResponse>))
)]
pub async fn accept(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(token): PathParams<String>,
) -> Result<Json<DetailsResponse<GroupResponse>>, HttpError> {
    let services = &state.services;
    let group = services.invites.accept(caller.person, &token).await?;
    Ok(Json(DetailsResponse {
        data: groups::view(&services.people, group),
    }))
}

fn view(invite: &Invite) -> InviteResponse {
    InviteResponse {
        id: invite.id,
        token: None,
        url: None,
        created_by: invite.created_by,
        expires_at: stamp(invite.expires_at),
        created_at: stamp(invite.created_at),
    }
}
