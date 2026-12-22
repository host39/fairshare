//! Receipt pictures, and what AI reads from them.

use axum::Json;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{DefaultBodyLimit, Multipart, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use fairshare_contracts::{
    DetailsResponse, DraftInput, DraftResponse, DraftSplit, ReceiptResponse, ScanInput, ScanItem,
    ScanResponse,
};
use fairshare_core::DomainError;
use fairshare_core::domains::assist::DraftRequest;
use fairshare_core::domains::receipt::{MAX_SIZE, Receipt};
use fairshare_middleware::{Caller, HttpError, JsonBody, OptionalJson, PathParams};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::views::{self, split_value, stamp};

/// The picture and the multipart lines around it.
pub const MAX_UPLOAD: usize = MAX_SIZE + (1 << 20);

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(open))
}

pub fn uploads() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(upload))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
}

/// Routes that ask the AI provider, which costs the host money.
pub fn assisted() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(scan))
        .routes(routes!(draft))
}

/// The upload form, for the OpenAPI document.
#[derive(ToSchema)]
#[expect(dead_code, reason = "only describes the form")]
pub struct Upload {
    /// A JPEG, PNG, WebP or HEIC picture of at most 10 MB.
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

/// Stores a picture until an expense uses it. Unused pictures are deleted after a day.
#[utoipa::path(
    post, path = "/receipts", tag = "receipts",
    request_body(content = Upload, content_type = "multipart/form-data"),
    responses((status = CREATED, body = DetailsResponse<ReceiptResponse>))
)]
pub async fn upload(
    State(state): State<AppState>,
    caller: Caller,
    form: Result<Multipart, MultipartRejection>,
) -> Result<(StatusCode, Json<DetailsResponse<ReceiptResponse>>), HttpError> {
    let data = picture(form).await?;
    let receipt = state.services.receipts.upload(caller.person, data).await?;
    let data = view(&receipt);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

pub fn view(receipt: &Receipt) -> ReceiptResponse {
    ReceiptResponse {
        id: receipt.id,
        content_type: receipt.image.content_type().to_owned(),
        size: receipt.size,
        created_at: stamp(receipt.created_at),
    }
}

/// The picture in an upload form.
pub async fn picture(form: Result<Multipart, MultipartRejection>) -> Result<Vec<u8>, HttpError> {
    let mut form = form.map_err(|_| missing())?;
    while let Some(field) = form.next_field().await.map_err(|error| broken(&error))? {
        if field.name() == Some("file") {
            let data = field.bytes().await.map_err(|error| broken(&error))?;
            return Ok(data.into());
        }
    }
    Err(missing().into())
}

fn missing() -> DomainError {
    DomainError::invalid("file", "Upload the image as multipart form field \"file\".")
}

fn broken(error: &axum::extract::multipart::MultipartError) -> HttpError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return HttpError::status(
            StatusCode::PAYLOAD_TOO_LARGE,
            "The image is too large. The limit is 10 MB.",
            "PAYLOAD_TOO_LARGE",
        );
    }
    missing().into()
}

/// The picture itself, for whoever can see its expense.
#[utoipa::path(
    get, path = "/receipts/{receiptId}", tag = "receipts", params(("receiptId" = Uuid, Path)),
    responses((status = OK, content_type = "image/*", body = Vec<u8>))
)]
pub async fn open(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<impl IntoResponse, HttpError> {
    let (receipt, data) = state.services.receipts.open(caller.person, id).await?;
    let headers = [
        (CONTENT_TYPE, receipt.image.content_type()),
        (CACHE_CONTROL, "private, max-age=86400"),
        (CONTENT_SECURITY_POLICY, "default-src 'none'"),
    ];
    Ok((
        headers.map(|(name, value)| (name, HeaderValue::from_static(value))),
        data,
    ))
}

/// Reads a receipt with AI.
#[utoipa::path(
    post, path = "/receipts/{receiptId}/scan", tag = "receipts",
    params(("receiptId" = Uuid, Path)), request_body = ScanInput,
    responses((status = OK, body = DetailsResponse<ScanResponse>))
)]
pub async fn scan(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    OptionalJson(input): OptionalJson<ScanInput>,
) -> Result<Json<DetailsResponse<ScanResponse>>, HttpError> {
    let receipts = &state.services.receipts;
    let scan = receipts.scan(caller.person, id, &input.currency).await?;
    Ok(Json(DetailsResponse {
        data: ScanResponse {
            merchant: scan.merchant,
            date: scan.date.map(|date| date.to_string()),
            currency: scan.currency.to_owned(),
            items: scan
                .items
                .into_iter()
                .map(|item| ScanItem {
                    name: item.name,
                    quantity: item.quantity,
                    amount: item.amount,
                })
                .collect(),
            subtotal: scan.subtotal,
            tax: scan.tax,
            tip: scan.tip,
            total: scan.total,
            category: scan.category.to_owned(),
        },
    }))
}

/// Drafts an expense from a sentence, a receipt or both. Nothing is saved.
#[utoipa::path(
    post, path = "/ai/expense-draft", tag = "receipts", request_body = DraftInput,
    responses((status = OK, body = DetailsResponse<DraftResponse>))
)]
pub async fn draft(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<DraftInput>,
) -> Result<Json<DetailsResponse<DraftResponse>>, HttpError> {
    let request = DraftRequest {
        text: input.text,
        group: input.group_id,
        receipt: input.receipt_id,
    };
    let draft = state.services.assist.draft(caller.person, request).await?;
    Ok(Json(DetailsResponse {
        data: DraftResponse {
            group_id: draft.group,
            receipt_id: draft.receipt,
            description: draft.description,
            currency: draft.currency.to_owned(),
            total: draft.total,
            date: draft.date.to_string(),
            category: draft.category.to_owned(),
            split_method: draft.method.as_str().to_owned(),
            payers: views::payers(draft.payers),
            splits: draft
                .splits
                .into_iter()
                .map(|split| DraftSplit {
                    user_id: split.person,
                    value: split_value(&split.value),
                })
                .collect(),
            items: views::items(draft.items),
            tax: draft.tax,
            tip: draft.tip,
            warnings: draft.warnings,
        },
    }))
}
