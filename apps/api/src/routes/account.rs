//! The signed-in person: profile, switches and balances.

use axum::Json;
use axum::extract::State;
use fairshare_contracts::{
    DetailsResponse, MePatch, MeResponse, MyBalances, Notifications, Switches, SwitchesPatch,
};
use fairshare_core::domains::person::{self, Person, PersonPatch, PersonService};
use fairshare_middleware::{Caller, HttpError, JsonBody};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::views;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(me, update))
        .routes(routes!(my_balances))
}

/// The signed-in person.
#[utoipa::path(
    get, path = "/me", tag = "account",
    responses((status = OK, body = DetailsResponse<MeResponse>))
)]
pub async fn me(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<Json<DetailsResponse<MeResponse>>, HttpError> {
    let people = &state.services.people;
    let person = people.get(caller.person).await?;
    // The address is changed at sign-in, so the profile picks it up here.
    let account = state.accounts.account(caller.account).await?;
    let person = people
        .follow_email(person, account.email.as_deref())
        .await?;
    Ok(Json(DetailsResponse {
        data: view(people, &person, caller.role()),
    }))
}

/// Changes the profile. What is left out stays.
#[utoipa::path(
    patch, path = "/me", tag = "account", request_body = MePatch,
    responses((status = OK, body = DetailsResponse<MeResponse>))
)]
pub async fn update(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<MePatch>,
) -> Result<Json<DetailsResponse<MeResponse>>, HttpError> {
    let people = &state.services.people;
    let person = people.update(caller.person, patch(input)).await?;
    Ok(Json(DetailsResponse {
        data: view(people, &person, caller.role()),
    }))
}

/// What everyone owes the signed-in person and the other way round, per currency.
#[utoipa::path(
    get, path = "/me/balances", tag = "account",
    responses((status = OK, body = DetailsResponse<MyBalances>))
)]
pub async fn my_balances(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<Json<DetailsResponse<MyBalances>>, HttpError> {
    let totals = state.services.balances.totals(caller.person).await?;
    Ok(Json(DetailsResponse {
        data: MyBalances {
            balances: views::balances(&totals.net),
            owed: views::balances(&totals.owed),
            owing: views::balances(&totals.owing),
        },
    }))
}

pub fn view(people: &PersonService, person: &Person, role: &str) -> MeResponse {
    MeResponse {
        user: views::user(people, person),
        timezone: person.timezone.clone(),
        notifications: Notifications {
            email: switches(person.notifications.email),
            push: switches(person.notifications.push),
        },
        gravatar: person.gravatar,
        role: role.to_owned(),
        account_id: person.account_id.unwrap_or_default(),
        encrypted: person.is_encrypted,
    }
}

fn switches(switches: person::Switches) -> Switches {
    Switches {
        expense_added: switches.expense_added,
        expense_updated: switches.expense_updated,
        payment_received: switches.payment_received,
        added_to_group: switches.added_to_group,
        reminders: switches.reminders,
        approvals: switches.approvals,
    }
}

fn patch(input: MePatch) -> PersonPatch {
    PersonPatch {
        name: input.name,
        default_currency: input.default_currency,
        timezone: input.timezone,
        avatar_color: input.avatar_color,
        gravatar: input.gravatar,
        notifications: input.notifications.map(|patch| person::NotificationsPatch {
            email: switches_patch(patch.email),
            push: switches_patch(patch.push.unwrap_or_default()),
        }),
    }
}

fn switches_patch(patch: SwitchesPatch) -> person::SwitchesPatch {
    person::SwitchesPatch {
        expense_added: patch.expense_added,
        expense_updated: patch.expense_updated,
        payment_received: patch.payment_received,
        added_to_group: patch.added_to_group,
        reminders: patch.reminders,
        approvals: patch.approvals,
    }
}
