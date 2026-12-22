//! Groups, their members and their balances.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use fairshare_contracts::{
    DefaultSplit, DetailsResponse, GroupBalances, GroupCreate, GroupPatch, GroupResponse, Invitee,
    ListResponse, MemberBalance,
};
use fairshare_core::DomainResult;
use fairshare_core::domains::group::{self, GroupView, NewGroup};
use fairshare_core::domains::person::PersonService;
use fairshare_core::shared::money::tidy;
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};
use crate::routes::views::{self, stamp};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(get, update, delete))
        .routes(routes!(remove_member))
        .routes(routes!(balances))
}

/// Routes that can send someone an email.
pub fn social() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create))
        .routes(routes!(add_member))
}

#[derive(Clone, Copy, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GroupQuery {
    /// Also returns archived groups.
    #[serde(default)]
    archived: bool,
}

/// The signed-in person's groups.
#[utoipa::path(
    get, path = "/groups", tag = "groups", params(GroupQuery, Page),
    responses((status = OK, body = ListResponse<GroupResponse>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(filter): QueryParams<GroupQuery>,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<GroupResponse>>, HttpError> {
    let services = &state.services;
    let groups = services
        .groups
        .list(caller.person, filter.archived, page.open())
        .await?;
    Ok(Json(query::list(groups, |group| {
        view(&services.people, group)
    })))
}

/// Creates a group. Sending the same `id` again returns the group instead of a second one.
#[utoipa::path(
    post, path = "/groups", tag = "groups", request_body = GroupCreate,
    responses((status = CREATED, body = DetailsResponse<GroupResponse>))
)]
pub async fn create(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<GroupCreate>,
) -> Result<(StatusCode, Json<DetailsResponse<GroupResponse>>), HttpError> {
    let services = &state.services;
    let group = NewGroup {
        id: input.id,
        patch: patch(input.group)?,
        members: input.members.into_iter().map(invitee).collect(),
        people: Vec::new(),
    };
    let group = services.groups.create(caller.person, group).await?;
    let data = view(&services.people, group);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// One group.
#[utoipa::path(
    get, path = "/groups/{groupId}", tag = "groups", params(("groupId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<GroupResponse>))
)]
pub async fn get(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<GroupResponse>>, HttpError> {
    let services = &state.services;
    let group = services.groups.get(caller.person, id).await?;
    Ok(Json(DetailsResponse {
        data: view(&services.people, group),
    }))
}

/// Changes a group. What is left out stays, and `defaultSplit: null` clears the default split.
#[utoipa::path(
    patch, path = "/groups/{groupId}", tag = "groups", params(("groupId" = Uuid, Path)),
    request_body = GroupPatch,
    responses((status = OK, body = DetailsResponse<GroupResponse>))
)]
pub async fn update(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(input): JsonBody<GroupPatch>,
) -> Result<Json<DetailsResponse<GroupResponse>>, HttpError> {
    let services = &state.services;
    let group = services
        .groups
        .update(caller.person, id, patch(input)?)
        .await?;
    Ok(Json(DetailsResponse {
        data: view(&services.people, group),
    }))
}

/// Deletes a settled group with its expenses.
#[utoipa::path(
    delete, path = "/groups/{groupId}", tag = "groups", params(("groupId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn delete(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.groups.delete(caller.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Adds someone by email address, or by name alone.
#[utoipa::path(
    post, path = "/groups/{groupId}/members", tag = "groups", params(("groupId" = Uuid, Path)),
    request_body = Invitee,
    responses((status = CREATED, body = DetailsResponse<GroupResponse>))
)]
pub async fn add_member(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(input): JsonBody<Invitee>,
) -> Result<(StatusCode, Json<DetailsResponse<GroupResponse>>), HttpError> {
    let services = &state.services;
    let group = services
        .groups
        .add_member(caller.person, id, invitee(input))
        .await?;
    let data = view(&services.people, group);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// Removes a member who is settled up, or leaves the group.
#[utoipa::path(
    delete, path = "/groups/{groupId}/members/{userId}", tag = "groups",
    params(("groupId" = Uuid, Path), ("userId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn remove_member(
    State(state): State<AppState>,
    caller: Caller,
    PathParams((id, member)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    state
        .services
        .groups
        .remove_member(caller.person, id, member)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Who is ahead or behind in a group, and who should pay whom.
#[utoipa::path(
    get, path = "/groups/{groupId}/balances", tag = "groups", params(("groupId" = Uuid, Path)),
    responses((status = OK, body = DetailsResponse<GroupBalances>))
)]
pub async fn balances(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<DetailsResponse<GroupBalances>>, HttpError> {
    let sheet = state.services.groups.balances(caller.person, id).await?;
    Ok(Json(DetailsResponse {
        data: GroupBalances {
            members: sheet
                .members
                .iter()
                .map(|(person, balances)| MemberBalance {
                    user_id: *person,
                    balances: views::balances(balances),
                })
                .collect(),
            debts: views::debts(sheet.debts),
        },
    }))
}

pub fn view(people: &PersonService, view: GroupView) -> GroupResponse {
    let GroupView {
        group,
        people: members,
        balances,
    } = view;
    let default_split = group.effective_split().map(|split| DefaultSplit {
        method: split.method.as_str().to_owned(),
        values: split
            .values
            .iter()
            .map(|(person, value)| (*person, tidy(value)))
            .collect(),
    });
    GroupResponse {
        id: group.id,
        kind: group.kind.as_str().to_owned(),
        default_currency: group.default_currency.to_owned(),
        simplify_debts: group.simplify_debts,
        archived: group.archived_at.is_some(),
        created_at: stamp(group.created_at),
        updated_at: stamp(group.updated_at),
        members: members
            .iter()
            .map(|person| views::user(people, person))
            .collect(),
        balances: views::balances(&balances),
        default_split,
        name: group.name,
        emoji: group.emoji,
        color: group.color,
    }
}

pub fn patch(input: GroupPatch) -> DomainResult<group::GroupPatch> {
    let default_split = match input.default_split {
        None => None,
        Some(None) => Some(None),
        Some(Some(split)) => Some(Some(group::DefaultSplit {
            method: split.method.parse()?,
            values: split.values,
        })),
    };
    Ok(group::GroupPatch {
        name: input.name,
        kind: input.kind,
        default_currency: input.default_currency,
        simplify_debts: input.simplify_debts,
        emoji: input.emoji,
        color: input.color,
        archived: input.archived,
        default_split,
    })
}

fn invitee(input: Invitee) -> group::Invitee {
    group::Invitee {
        email: input.email.unwrap_or_default(),
        name: input.name.unwrap_or_default(),
    }
}
