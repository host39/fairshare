//! Encrypted records, files and groups. Everyone here is named by their account's id, which their
//! keys belong to.

use axum::Json;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use fairshare_contracts::{
    DetailsResponse, ListResponse, SealedOutcome, SealedPage, SealedRecord, SealedSaved,
    SealedWrites, SpaceInput, SpaceInvite, SpaceJoinInput, SpaceJoinResponse, SpaceMember,
    SpaceResponse,
};
use fairshare_core::domains::sealed::{MAX_BATCH, MAX_FILE, Record, Space, Write};
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams, RawBody};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::views::{stamp, version};

/// Records of one request.
const MAX_BODY: usize = 8 << 20;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(spaces, create))
        .routes(routes!(delete))
        .routes(routes!(read, write))
        .routes(routes!(members))
        .routes(routes!(remove))
        .routes(routes!(uninvite))
        .routes(routes!(delete_file))
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

pub fn social() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(invite))
        .routes(routes!(join))
}

pub fn files() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(put_file, open_file))
        .layer(DefaultBodyLimit::max(MAX_FILE))
}

/// Your own space and your encrypted groups, also those you asked to join.
#[utoipa::path(
    get, path = "/sealed", tag = "encryption",
    responses((status = OK, body = ListResponse<SpaceResponse>))
)]
pub async fn spaces(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<Json<ListResponse<SpaceResponse>>, HttpError> {
    let spaces = state.services.sealed.spaces(caller.account).await?;
    Ok(Json(ListResponse {
        total: spaces.len() as u64,
        items: spaces.iter().map(space).collect(),
    }))
}

/// Makes a space for a group whose key you just made. Sending it twice makes one.
#[utoipa::path(
    post, path = "/sealed", tag = "encryption", request_body = SpaceInput,
    responses((status = CREATED, body = DetailsResponse<SpaceResponse>))
)]
pub async fn create(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<SpaceInput>,
) -> Result<(StatusCode, Json<DetailsResponse<SpaceResponse>>), HttpError> {
    let created = state
        .services
        .sealed
        .create(caller.account, input.id)
        .await?;
    let data = space(&created);
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// Deletes a group with everything in it, and its key. Only a manager may.
#[utoipa::path(
    delete, path = "/sealed/{spaceId}", tag = "encryption", params(("spaceId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn delete(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.sealed.delete(caller.account, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone, Copy, Debug, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub struct Cursor {
    /// The revision of the last record you have.
    #[serde(default)]
    after: i64,
    limit: Option<usize>,
}

/// What changed in a space after a revision, deleted records included.
#[utoipa::path(
    get, path = "/sealed/{spaceId}/records", tag = "encryption",
    params(("spaceId" = Uuid, Path), Cursor),
    responses((status = OK, body = DetailsResponse<SealedPage>))
)]
pub async fn read(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    QueryParams(cursor): QueryParams<Cursor>,
) -> Result<Json<DetailsResponse<SealedPage>>, HttpError> {
    let sealed = &state.services.sealed;
    let limit = cursor.limit.unwrap_or(MAX_BATCH);
    let page = sealed.read(caller.account, id, cursor.after, limit).await?;
    Ok(Json(DetailsResponse {
        data: SealedPage {
            records: page.records.into_iter().map(record).collect(),
            more: page.has_more,
        },
    }))
}

/// Saves encrypted records. One that changed since the version you name is left alone and comes
/// back.
#[utoipa::path(
    post, path = "/sealed/{spaceId}/records", tag = "encryption",
    params(("spaceId" = Uuid, Path)), request_body = SealedWrites,
    responses((status = OK, body = DetailsResponse<SealedOutcome>))
)]
pub async fn write(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
    JsonBody(input): JsonBody<SealedWrites>,
) -> Result<Json<DetailsResponse<SealedOutcome>>, HttpError> {
    let writes = input.records.into_iter().map(|record| Write {
        id: record.id,
        base: record.version,
        // A deleted record has no key.
        kid: if record.sealed.is_some() {
            record.kid
        } else {
            String::new()
        },
        sealed: record.sealed,
    });
    let sealed = &state.services.sealed;
    let batch = sealed.write(caller.account, id, writes.collect()).await?;
    let saved = batch.saved.into_iter().map(|saved| SealedSaved {
        id: saved.id,
        version: saved.version,
    });
    Ok(Json(DetailsResponse {
        data: SealedOutcome {
            saved: saved.collect(),
            conflicts: batch.conflicts.into_iter().map(record).collect(),
        },
    }))
}

/// Everyone who made, joined or asked to join a group.
#[utoipa::path(
    get, path = "/sealed/{spaceId}/members", tag = "encryption",
    params(("spaceId" = Uuid, Path)),
    responses((status = OK, body = ListResponse<SpaceMember>))
)]
pub async fn members(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<Json<ListResponse<SpaceMember>>, HttpError> {
    let members = state.services.sealed.people(caller.account, id).await?;
    Ok(Json(ListResponse {
        total: members.len() as u64,
        items: members
            .into_iter()
            .map(|(person, account, joined_at)| SpaceMember {
                id: account,
                name: person.name,
                email: person.email,
                avatar_color: person.avatar_color,
                joined_at: stamp(joined_at),
            })
            .collect(),
    }))
}

/// Takes someone who no longer has the group's key off its list, or turns down a request. Anyone
/// may remove themselves. The group goes with its last member.
#[utoipa::path(
    delete, path = "/sealed/{spaceId}/members/{accountId}", tag = "encryption",
    params(("spaceId" = Uuid, Path), ("accountId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn remove(
    State(state): State<AppState>,
    caller: Caller,
    PathParams((id, account)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    let sealed = &state.services.sealed;
    sealed.remove(caller.account, id, account).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A new link to a group, good for 14 days. It replaces your last one.
#[utoipa::path(
    post, path = "/sealed/{spaceId}/invites", tag = "encryption",
    params(("spaceId" = Uuid, Path)),
    responses((status = CREATED, body = DetailsResponse<SpaceInvite>))
)]
pub async fn invite(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<(StatusCode, Json<DetailsResponse<SpaceInvite>>), HttpError> {
    let issued = state.services.sealed.invite(caller.account, id).await?;
    let data = SpaceInvite {
        token: issued.token,
        expires_at: stamp(issued.expires_at),
    };
    Ok((StatusCode::CREATED, Json(DetailsResponse { data })))
}

/// Ends every link to a group.
#[utoipa::path(
    delete, path = "/sealed/{spaceId}/invites", tag = "encryption",
    params(("spaceId" = Uuid, Path)), responses((status = NO_CONTENT))
)]
pub async fn uninvite(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.sealed.uninvite(caller.account, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Asks to join the group a link leads to. One of its managers then hands over the key.
#[utoipa::path(
    post, path = "/sealed/join", tag = "encryption", request_body = SpaceJoinInput,
    responses((status = OK, body = DetailsResponse<SpaceJoinResponse>))
)]
pub async fn join(
    State(state): State<AppState>,
    caller: Caller,
    JsonBody(input): JsonBody<SpaceJoinInput>,
) -> Result<Json<DetailsResponse<SpaceJoinResponse>>, HttpError> {
    let sealed = &state.services.sealed;
    let (joined, inviter, person) = sealed.ask(caller.account, &input.token).await?;
    Ok(Json(DetailsResponse {
        data: SpaceJoinResponse {
            space: space(&joined),
            inviter_id: inviter,
            inviter_name: person.name,
        },
    }))
}

#[derive(Clone, Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileKey {
    /// The key it is encrypted with.
    #[serde(default)]
    kid: String,
}

/// Keeps an encrypted file, such as a receipt.
#[utoipa::path(
    put, path = "/sealed/{spaceId}/files/{fileId}", tag = "encryption",
    params(("spaceId" = Uuid, Path), ("fileId" = Uuid, Path), FileKey),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"),
    responses((status = NO_CONTENT))
)]
pub async fn put_file(
    State(state): State<AppState>,
    caller: Caller,
    PathParams((space, id)): PathParams<(Uuid, Uuid)>,
    QueryParams(key): QueryParams<FileKey>,
    RawBody(data): RawBody,
) -> Result<StatusCode, HttpError> {
    let sealed = &state.services.sealed;
    sealed
        .put_file(caller.account, space, id, &key.kid, data.into())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// An encrypted file.
#[utoipa::path(
    get, path = "/sealed/{spaceId}/files/{fileId}", tag = "encryption",
    params(("spaceId" = Uuid, Path), ("fileId" = Uuid, Path)),
    responses((status = OK, content_type = "application/octet-stream", body = Vec<u8>))
)]
pub async fn open_file(
    State(state): State<AppState>,
    caller: Caller,
    PathParams((space, id)): PathParams<(Uuid, Uuid)>,
) -> Result<impl IntoResponse, HttpError> {
    let sealed = &state.services.sealed;
    let data = sealed.open_file(caller.account, space, id).await?;
    let headers = [
        (CONTENT_TYPE, "application/octet-stream"),
        (CACHE_CONTROL, "private, max-age=86400"),
    ];
    Ok((
        headers.map(|(name, value)| (name, HeaderValue::from_static(value))),
        data,
    ))
}

/// Deletes an encrypted file. Succeeds when there is none.
#[utoipa::path(
    delete, path = "/sealed/{spaceId}/files/{fileId}", tag = "encryption",
    params(("spaceId" = Uuid, Path), ("fileId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn delete_file(
    State(state): State<AppState>,
    caller: Caller,
    PathParams((space, id)): PathParams<(Uuid, Uuid)>,
) -> Result<StatusCode, HttpError> {
    let sealed = &state.services.sealed;
    sealed.delete_file(caller.account, space, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn space(space: &Space) -> SpaceResponse {
    SpaceResponse {
        id: space.id,
        personal: space.account.is_some(),
        revision: space.revision,
    }
}

fn record(record: Record) -> SealedRecord {
    SealedRecord {
        id: record.id,
        version: record.version,
        revision: record.revision,
        author: record.author,
        kid: record.kid,
        sealed: record.sealed,
        updated_at: version(record.updated_at),
    }
}
