//! The step between signing in and using the app: an account waits until the sign-up mode, an
//! invitation or an administrator lets it in.

use axum::Json;
use axum::extract::State;
use fairshare_contracts::{DetailsResponse, JoinInput, JoinResponse, JoinStatus};
use fairshare_core::domains::signup::Admission;
use fairshare_middleware::{Applicant, HttpError, OptionalJson};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::account;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(join))
}

/// Asks to use the server, with an invite link's token when there is one. Asking again is fine and
/// tells how the request stands.
#[utoipa::path(
    post, path = "/join", tag = "account", request_body = JoinInput,
    responses((status = OK, body = DetailsResponse<JoinResponse>))
)]
pub async fn join(
    State(state): State<AppState>,
    applicant: Applicant,
    OptionalJson(input): OptionalJson<JoinInput>,
) -> Result<Json<DetailsResponse<JoinResponse>>, HttpError> {
    let services = &state.services;
    let account = state.accounts.account(applicant.account).await?;
    let admission = if applicant.is_pending {
        let invite = input.invite.as_deref();
        services.signup.join(&account, invite).await?
    } else {
        Admission::Joined(Box::new(services.signup.enroll(&account).await?))
    };
    let (status, me) = match admission {
        Admission::Joined(person) => (
            JoinStatus::Joined,
            Some(account::view(&services.people, &person, applicant.role)),
        ),
        Admission::Waiting => (JoinStatus::Waiting, None),
        Admission::Declined => (JoinStatus::Declined, None),
    };
    Ok(Json(DetailsResponse {
        data: JoinResponse { status, me },
    }))
}
