//! The devices that get push notifications.

use axum::Json;
use axum::extract::State;
use axum::http::header::USER_AGENT;
use axum::http::{HeaderMap, StatusCode};
use fairshare_contracts::{
    DetailsResponse, ListResponse, PushDeviceInput, PushDeviceResponse, PushTestResponse,
};
use fairshare_core::DomainError;
use fairshare_core::domains::push::{Device, DeviceInput};
use fairshare_middleware::{Caller, HttpError, JsonBody, PathParams, QueryParams};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::config::AppState;
use crate::routes::query::{self, Page};
use crate::routes::views::stamp;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(remove))
}

/// Registering makes the server contact an address someone chose.
pub fn registration() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(register))
}

pub fn testing() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(test))
}

/// The signed-in person's devices.
#[utoipa::path(
    get, path = "/me/push-subscriptions", tag = "push", params(Page),
    responses((status = OK, body = ListResponse<PushDeviceResponse>))
)]
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    QueryParams(page): QueryParams<Page>,
) -> Result<Json<ListResponse<PushDeviceResponse>>, HttpError> {
    let push = &state.services.push;
    let devices = push.list(caller.person, page.open()).await?;
    Ok(Json(query::list(devices, view)))
}

/// Registers this device. It is forgotten when its session ends.
#[utoipa::path(
    post, path = "/me/push-subscriptions", tag = "push", request_body = PushDeviceInput,
    responses(
        (status = CREATED, body = DetailsResponse<PushDeviceResponse>),
        (status = OK, description = "Known already", body = DetailsResponse<PushDeviceResponse>)
    )
)]
pub async fn register(
    State(state): State<AppState>,
    caller: Caller,
    headers: HeaderMap,
    JsonBody(input): JsonBody<PushDeviceInput>,
) -> Result<(StatusCode, Json<DetailsResponse<PushDeviceResponse>>), HttpError> {
    let session = caller.session.ok_or_else(|| {
        DomainError::internal(
            "routes.push.session-missing",
            "sessions_only is not in place",
        )
    })?;
    let label = if input.label.trim().is_empty() {
        let agent = headers
            .get(USER_AGENT)
            .and_then(|agent| agent.to_str().ok());
        label(agent.unwrap_or_default())
    } else {
        input.label
    };
    let input = DeviceInput {
        endpoint: input.endpoint,
        p256dh: input.keys.p256dh,
        auth: input.keys.auth,
        platform: input.platform,
        label,
    };
    let push = &state.services.push;
    let (device, is_new) = push.register(caller.person, session, &input).await?;
    let status = if is_new {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let data = view(device);
    Ok((status, Json(DetailsResponse { data })))
}

/// Forgets a device.
#[utoipa::path(
    delete, path = "/me/push-subscriptions/{subscriptionId}", tag = "push",
    params(("subscriptionId" = Uuid, Path)),
    responses((status = NO_CONTENT))
)]
pub async fn remove(
    State(state): State<AppState>,
    caller: Caller,
    PathParams(id): PathParams<Uuid>,
) -> Result<StatusCode, HttpError> {
    state.services.push.remove(caller.person, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sends a test notification to every device of the signed-in person.
#[utoipa::path(
    post, path = "/me/push-subscriptions/test", tag = "push",
    responses((status = OK, body = DetailsResponse<PushTestResponse>))
)]
pub async fn test(
    State(state): State<AppState>,
    caller: Caller,
) -> Result<Json<DetailsResponse<PushTestResponse>>, HttpError> {
    let report = state.services.push.test(caller.person).await?;
    Ok(Json(DetailsResponse {
        data: PushTestResponse {
            sent: report.sent,
            failed: report.failed,
            removed: report.removed,
        },
    }))
}

fn view(device: Device) -> PushDeviceResponse {
    PushDeviceResponse {
        id: device.id,
        platform: device.platform.as_str().to_owned(),
        label: device.label,
        endpoint: device.endpoint,
        created_at: stamp(device.created_at),
        last_success_at: device.last_success_at.map(stamp),
        failures: device.failures,
    }
}

/// Browsers name each other in their User-Agent, so the more specific ones come first.
const BROWSERS: [(&str, &str); 6] = [
    ("Edg/", "Edge"),
    ("OPR/", "Opera"),
    ("Firefox/", "Firefox"),
    ("Chrome/", "Chrome"),
    ("Safari/", "Safari"),
    ("Dart/", "App"),
];
const SYSTEMS: [(&str, &str); 7] = [
    ("Android", "Android"),
    ("iPhone", "iPhone"),
    ("iPad", "iPad"),
    ("Windows", "Windows"),
    ("Mac OS", "macOS"),
    ("CrOS", "ChromeOS"),
    ("Linux", "Linux"),
];

/// Names a device that sent no label, for example "Firefox on Linux".
fn label(agent: &str) -> String {
    let find = |names: &[(&str, &'static str)]| {
        names
            .iter()
            .find(|(token, _)| agent.contains(token))
            .map(|(_, name)| *name)
    };
    match (find(&BROWSERS), find(&SYSTEMS)) {
        (Some(browser), Some(system)) => format!("{browser} on {system}"),
        (Some(name), None) | (None, Some(name)) => name.to_owned(),
        (None, None) => "Device".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_devices() {
        for (agent, name) in [
            (
                "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
                "Firefox on Linux",
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0",
                "Edge on Windows",
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 \
                 Version/19.0 Mobile/15E148 Safari/604.1",
                "Safari on iPhone",
            ),
            ("Dart/3.9 (dart:io)", "App"),
            ("Something for Android", "Android"),
            ("", "Device"),
        ] {
            assert_eq!(label(agent), name);
        }
    }
}
