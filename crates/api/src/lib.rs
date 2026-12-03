pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod routes;

#[cfg(feature = "embed-web")]
pub mod static_assets;

use axum::{
    Router,
    http::{HeaderValue, Method, header},
};
use sqlx::SqlitePool;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
}

pub fn app(state: AppState, cors_origin: &str) -> Router {
    let cors = match HeaderValue::from_str(cors_origin) {
        Ok(origin) => CorsLayer::new()
            .allow_origin(origin)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([header::CONTENT_TYPE])
            // Session cookies are cross-origin in development (Vite on :5173).
            .allow_credentials(true),
        Err(_) => CorsLayer::new(),
    };

    let router = Router::new()
        .merge(routes::router())
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state);

    // With `embed-web`, unmatched routes serve the SPA (and its client-side routes).
    #[cfg(feature = "embed-web")]
    let router = router.fallback(static_assets::serve);

    router
}
