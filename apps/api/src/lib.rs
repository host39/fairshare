//! HTTP adapter: builds the axum app from its dependencies.
//!
//! The server gets its dependencies from [`helpers::bootstrap::ApiContext::create`].
//! Route handlers never wire services themselves.

pub mod config;
pub mod helpers;
pub mod routes;

use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn;
use fairshare_database::DbPool;
use fairshare_middleware::{
    AuthAccounts, ClientAddress, CorsOptions, Gate, catch_panics, cors, method_not_allowed,
    not_found, request_id, request_logger, security_headers,
};
use rsauth::RsAuth;

pub use crate::config::{AppConfig, AppState, Services};

pub struct AppDependencies {
    pub config: AppConfig,
    pub db: DbPool,
    pub auth: RsAuth,
    pub accounts: Arc<AuthAccounts>,
    pub services: Services,
}

pub fn create_app(dependencies: AppDependencies) -> Router {
    let AppDependencies {
        config,
        db,
        auth,
        accounts,
        services,
    } = dependencies;

    let cors_options = CorsOptions {
        allow_localhost: config.environment.is_local(),
        allowed_origins: config.cors_allowed_origins.clone(),
    };
    let state = AppState {
        address: ClientAddress::new(auth.config().trusted_proxies()),
        config: Arc::new(config),
        db,
        accounts: accounts.clone(),
        services: services.clone(),
    };
    let gate = Gate {
        auth,
        accounts,
        people: services.people,
        signup: services.signup,
    };

    let (router, openapi) = routes::router(gate, &state).split_for_parts();
    let router = router.method_not_allowed_fallback(method_not_allowed);
    #[cfg(feature = "docs")]
    let router = if state.config.environment.is_local() {
        router.merge(routes::docs::router(openapi))
    } else {
        router
    };
    #[cfg(not(feature = "docs"))]
    drop(openapi);
    let mcp = state.config.mcp.then(|| {
        let api = router.clone().fallback(not_found);
        routes::mcp::router(api.with_state(state.clone()), state.address.clone())
    });
    let router = match &state.config.web_dir {
        Some(dir) => {
            let encrypted = state.config.base_url.scheme() == "https";
            router.merge(routes::web::router(dir.clone(), encrypted))
        }
        None => router
            .merge(routes::health::root_router())
            .fallback(not_found),
    };

    let router = router.with_state(state).merge(mcp.unwrap_or_default());

    // `layer` wraps everything added before it, so the last layer is the outermost.
    router
        .layer(catch_panics())
        .layer(from_fn(request_logger))
        .layer(from_fn(request_id))
        .layer(from_fn(security_headers))
        .layer(cors(cors_options))
}
