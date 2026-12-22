//! A friendly nudge to settle up.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use fairshare_contracts::{DetailsResponse, ReminderInput, ReminderResponse};
use fairshare_middleware::{Caller, HttpError, JsonBody};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::views::{self, stamp};

/// Routes that can send someone an email.
pub fn social() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(send))
}

/// Reminds someone who owes the signed-in person, at most once a day.
#[utoipa::path(
    post, path = "/reminders", tag = "friends", request_body = ReminderInput,
    responses((status = CREATED, body = DetailsResponse<ReminderResponse>))
)]
pub async fn send(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<ReminderInput>,
) -> Result<(StatusCode, Json<DetailsResponse<ReminderResponse>>), HttpError> {
    let reminder = state
        .services
        .reminders
        .send(caller.person, input.user_id, input.group_id)
        .await?;
    let data = ReminderResponse {
        id: reminder.id,
        user_id: reminder.to,
        group_id: reminder.group,
        balances: views::balances(&reminder.owed),
        emailed: reminder.emailed,
        sent_at: stamp(reminder.sent_at),
    };
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}
