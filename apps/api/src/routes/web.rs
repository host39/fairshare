//! The compiled web app, served next to the API when `WEB_DIR` is set.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use fairshare_middleware::not_found;
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
struct Web {
    dir: Arc<Path>,
    policy: HeaderValue,
}

/// Answers every path no API route has. `encrypted` tells whether people reach the server over
/// HTTPS; without it, the app may also connect over plain HTTP.
pub fn router<S>(dir: PathBuf, encrypted: bool) -> Router<S> {
    let connect = if encrypted { "https:" } else { "https: http:" };
    let policy = format!(
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
         style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob: https://gravatar.com https://*.gravatar.com; \
         font-src 'self' data:; connect-src 'self' blob: {connect}; worker-src 'self' blob:; \
         object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"
    );
    let web = Web {
        dir: dir.into(),
        policy: HeaderValue::try_from(policy).expect("a policy in ASCII"),
    };
    Router::new()
        .route("/", any(serve))
        .route("/{*path}", any(serve))
        .with_state(web)
}

async fn serve(State(web): State<Web>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    let is_read = matches!(*request.method(), Method::GET | Method::HEAD);
    if !is_read || is_server(&path) {
        return not_found().await;
    }
    let has_extension = Path::new(&path).extension().is_some();
    let (parts, _) = request.into_parts();
    let ask = || Request::from_parts(parts.clone(), Body::empty());

    let files = ServeDir::new(&web.dir).append_index_html_on_directories(false);
    let Ok(found) = files.oneshot(ask()).await;
    if found.status() != StatusCode::NOT_FOUND {
        return finish(found.into_response(), &web, cache_control(&path));
    }
    if has_extension {
        return not_found().await;
    }
    // A link into the app, such as /groups/123, which the app itself understands.
    let Ok(index) = ServeFile::new(web.dir.join("index.html"))
        .oneshot(ask())
        .await;
    finish(index.into_response(), &web, "no-cache")
}

fn is_server(path: &str) -> bool {
    ["/api", "/mcp"].iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// Flutter names its output without a content hash, so everything the app loads with its code is
/// checked on each visit and nobody runs half of an old build. Fonts and icons rarely change.
fn cache_control(path: &str) -> &'static str {
    if path.starts_with("/fonts/") || path.starts_with("/icons/") {
        "public, max-age=604800"
    } else {
        "no-cache"
    }
}

fn finish(mut response: Response, web: &Web, cache: &'static str) -> Response {
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(CONTENT_SECURITY_POLICY, web.policy.clone());
    response
}
