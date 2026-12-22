//! Turning encryption on and off for an account. The vault that holds its key is RSAuth's, at
//! `/api/auth/vault`.

use axum::Json;
use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use fairshare_contracts::{
    DecryptionInput, DetailsResponse, EncryptionBlocker, EncryptionInput, EncryptionResponse,
    ImportResponse, ReceiptResponse,
};
use fairshare_core::DomainError;
use fairshare_middleware::{Caller, HttpError, JsonBody};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::config::AppState;
use crate::routes::{receipts, transfer};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(status, discard))
}

pub fn switch() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(turn_on))
        .routes(routes!(turn_off))
        .layer(DefaultBodyLimit::max(transfer::MAX_BODY))
}

pub fn receipts() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(restore))
        .layer(DefaultBodyLimit::max(receipts::MAX_UPLOAD))
}

/// Whether the account is encrypted, and what stands in the way.
#[utoipa::path(
    get, path = "/encryption", tag = "encryption",
    responses((status = OK, body = DetailsResponse<EncryptionResponse>))
)]
pub async fn status(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<Json<DetailsResponse<EncryptionResponse>>, HttpError> {
    let status = state.services.encryption.status(caller.person).await?;
    let blockers = status.blockers.into_iter().map(|person| EncryptionBlocker {
        id: person.id,
        name: person.name,
    });
    Ok(Json(DetailsResponse {
        data: EncryptionResponse {
            encrypted: status.is_on,
            state: status.state,
            blockers: blockers.collect(),
        },
    }))
}

/// Deletes the encrypted copy of an account that is not encrypted, to start over.
#[utoipa::path(
    delete, path = "/encryption", tag = "encryption", responses((status = NO_CONTENT))
)]
pub async fn discard(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<StatusCode, HttpError> {
    state.services.encryption.discard(caller.person).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes the readable copy of everything, once the encrypted one is saved.
#[utoipa::path(
    post, path = "/encryption/on", tag = "encryption", request_body = EncryptionInput,
    responses((status = NO_CONTENT))
)]
pub async fn turn_on(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<EncryptionInput>,
) -> Result<StatusCode, HttpError> {
    let encryption = &state.services.encryption;
    encryption.turn_on(caller.person, &input.state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Brings everything back in readable form and deletes the encrypted copy, all or nothing.
#[utoipa::path(
    post, path = "/encryption/off", tag = "encryption", request_body = DecryptionInput,
    responses((status = OK, body = DetailsResponse<ImportResponse>))
)]
pub async fn turn_off(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<DecryptionInput>,
) -> Result<Json<DetailsResponse<ImportResponse>>, HttpError> {
    let bundle = transfer::bundle(input)?;
    let encryption = &state.services.encryption;
    let imported = encryption.turn_off(caller.person, bundle).await?;
    Ok(Json(DetailsResponse {
        data: transfer::view(imported),
    }))
}

/// Takes back a receipt in readable form, before encryption is turned off.
#[utoipa::path(
    post, path = "/encryption/receipts", tag = "encryption",
    request_body(content = receipts::Upload, content_type = "multipart/form-data"),
    responses((status = CREATED, body = DetailsResponse<ReceiptResponse>))
)]
pub async fn restore(
    State(state): State<AppState>,
    caller: Caller,
    form: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<DetailsResponse<ReceiptResponse>>), HttpError> {
    if !caller.is_encrypted {
        return Err(DomainError::business_rule(
            "Encryption is turned off for this account.",
            "ENCRYPTION_OFF",
        )
        .into());
    }
    let data = receipts::picture(form).await?;
    let receipt = state.services.receipts.restore(caller.person, data).await?;
    let data = receipts::view(&receipt);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}
