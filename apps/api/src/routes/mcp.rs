//! `/mcp`: the MCP tools over streamable HTTP. Each request brings its own token, and the tools
//! call the API's router in process, so a call passes the same guards and limits as any other.

use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::WWW_AUTHENTICATE;
use axum::http::{HeaderValue, Request as HttpRequest, Response as HttpResponse, StatusCode};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use fairshare_mcp::{FairshareMcp, Transport, TransportError, bearer};
use fairshare_middleware::{ClientAddress, HttpError, Limiter, REQUEST_TIMEOUT, deadline};
use http_body_util::BodyExt;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use tower::ServiceExt;

use crate::routes::{MAX_BODY, MINUTE};

/// Per client address, counted before the token is looked at.
const REQUESTS_PER_MINUTE: u32 = 300;

/// The API's own router.
struct InProcess(Router);

#[async_trait]
impl Transport for InProcess {
    async fn send(
        &self,
        request: HttpRequest<Vec<u8>>,
    ) -> Result<HttpResponse<Vec<u8>>, TransportError> {
        let response = match self.0.clone().oneshot(request.map(Body::from)).await {
            Ok(response) => response,
            Err(never) => match never {},
        };
        let (parts, body) = response.into_parts();
        let body = body.collect().await.map_err(TransportError::unreachable)?;
        Ok(HttpResponse::from_parts(parts, body.to_bytes().into()))
    }
}

/// Serves the tools on top of `api`, the router with every `/api/v1` route.
pub fn router(api: Router, address: ClientAddress) -> Router {
    let tools = FairshareMcp::new(Arc::new(InProcess(api)));
    // Requests carry a token, never a cookie, so a page that rebinds a name to this server gains
    // nothing, and the server cannot know every name a proxy gives it.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(MAX_BODY)
        .disable_allowed_hosts();
    let sessions = Arc::new(NeverSessionManager::default());
    let service = StreamableHttpService::new(move || Ok(tools.clone()), sessions, config);
    let limiter = Limiter::<IpAddr>::new(REQUESTS_PER_MINUTE, MINUTE);
    Router::new()
        .route_service("/mcp", service)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(from_fn(signed_in))
        .layer(from_fn_with_state((address, limiter), limit))
        .layer(from_fn_with_state(REQUEST_TIMEOUT, deadline))
}

async fn limit(
    State((address, limiter)): State<(ClientAddress, Arc<Limiter<IpAddr>>)>,
    request: Request,
    next: Next,
) -> Result<Response, HttpError> {
    limiter.check(address.key(request.extensions(), request.headers()))?;
    Ok(next.run(request).await)
}

/// Asks for a token before any MCP work. Whether the token is good, the API decides.
async fn signed_in(request: Request, next: Next) -> Response {
    if bearer(request.headers()).is_some() {
        return next.run(request).await;
    }
    let mut response = HttpError::status(
        StatusCode::UNAUTHORIZED,
        "Send an access token as a bearer token. Create one in Fairshare, under Account.",
        "UNAUTHORIZED",
    )
    .into_response();
    let scheme = HeaderValue::from_static("Bearer");
    response.headers_mut().insert(WWW_AUTHENTICATE, scheme);
    response
}
