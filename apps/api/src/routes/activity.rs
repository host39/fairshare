//! What happened lately.

use axum::Json;
use axum::extract::State;
use fairshare_contracts::{ActivityResponse, ListResponse};
use fairshare_core::domains::activity::{ActivityFilter, describe};
use fairshare_middleware::{Caller, HttpError, QueryParams};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};
use crate::routes::views::{self, stamp};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list))
}

#[derive(Clone, Copy, Debug, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct ActivityQuery {
    group_id: Option<Uuid>,
    expense_id: Option<Uuid>,
}

/// What happened around the signed-in person, newest first.
#[utoipa::path(
    get, path = "/activity", tag = "activity", params(ActivityQuery, Page),
    responses((status = OK, body = ListResponse<ActivityResponse>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(filter): QueryParams<ActivityQuery>,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<ActivityResponse>>, HttpError> {
    let services = &state.services;
    let activity = services
        .activity
        .list(ActivityFilter {
            person: caller.person,
            group: filter.group_id,
            expense: filter.expense_id,
            page: page.bounded(),
        })
        .await?;
    Ok(Json(query::list(activity, |(activity, actor)| {
        let event = activity.event;
        ActivityResponse {
            id: activity.id,
            kind: event.kind.as_str().to_owned(),
            actor: views::user(&services.people, &actor),
            group_id: event.group,
            expense_id: event.expense,
            summary: describe(&event, &actor.name),
            data: event.data.into_iter().collect(),
            created_at: stamp(activity.created_at),
        }
    })))
}
