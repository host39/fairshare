//! What an app needs to know about this server before anyone signs in.

use axum::Json;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::header::CACHE_CONTROL;
use axum::response::IntoResponse;
use fairshare_contracts::{CategoryResponse, ConfigResponse, Currency, DetailsResponse};
use fairshare_core::domains::expense::BUILT_IN;
use fairshare_core::shared::money::CURRENCIES;
use fairshare_middleware::HttpError;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(config))
}

/// The server's name, features, currencies and built-in categories.
#[utoipa::path(
    get, path = "/config", tag = "system",
    responses((status = OK, body = DetailsResponse<ConfigResponse>))
)]
pub async fn config(State(state): State<AppState>) -> Result<impl IntoResponse, HttpError> {
    let services = &state.services;
    let policy = services.signup.policy().await?;
    let public_key = services.push.public_key().map(str::to_owned);
    let data = ConfigResponse {
        app_name: state.config.app_name.clone(),
        ai_enabled: services.assist.is_enabled(),
        signup_mode: policy.mode.as_str().to_owned(),
        currencies: CURRENCIES
            .iter()
            .map(|currency| Currency {
                code: currency.code.to_owned(),
                name: currency.name.to_owned(),
                symbol: currency.symbol.to_owned(),
                exponent: currency.exponent,
            })
            .collect(),
        categories: BUILT_IN
            .iter()
            .map(|category| CategoryResponse {
                id: category.id.to_owned(),
                name: category.name.to_owned(),
                group: category.group.to_owned(),
                icon: category.icon.to_owned(),
            })
            .collect(),
        push_enabled: public_key.is_some(),
        vapid_public_key: public_key,
        gravatar_enabled: state.config.gravatar,
    };
    let cache = HeaderValue::from_static("public, max-age=300");
    Ok(([(CACHE_CONTROL, cache)], Json(DetailsResponse { data })))
}
