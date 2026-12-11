pub mod auth;
pub mod backup;
pub mod config;
pub mod db;
pub mod error;
pub mod item_names;
pub mod mail;
pub mod ocr;
pub mod rate_limit;
pub mod receipt_enrich;
pub mod receipt_parser;
pub mod routes;
pub mod scans;
pub mod security;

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
    /// Credential endpoints: 10 attempts per 5 minutes per client.
    pub auth_limit: std::sync::Arc<crate::rate_limit::RateLimiter>,
    pub trust_proxy: bool,
    pub secure_cookies: bool,
    /// Anyone may sign up; otherwise only with a group invite.
    pub open_registration: bool,
    /// Sends account email. Without it, addresses cannot be confirmed, so nobody is
    /// asked to, and forgotten passwords need `--set-password`.
    pub mail: Option<std::sync::Arc<crate::mail::Mailer>>,
    /// Account email: 5 per hour per account, and per client asking for a reset.
    pub mail_limit: std::sync::Arc<crate::rate_limit::RateLimiter>,
    pub ocr: std::sync::Arc<crate::ocr::OcrService>,
    /// Receipt parses: 30 per hour per account, on top of the IP-based auth limit.
    pub ocr_limit: std::sync::Arc<crate::rate_limit::RateLimiter>,
    /// Keeps scans as training data for allow-listed accounts; `None` disables it.
    pub scan_capture: Option<std::sync::Arc<crate::scans::ScanCapture>>,
}

impl AppState {
    /// Production defaults: ignore `X-Forwarded-For`, `Secure` cookies.
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            auth_limit: std::sync::Arc::new(crate::rate_limit::RateLimiter::new(
                10,
                std::time::Duration::from_secs(5 * 60),
            )),
            trust_proxy: false,
            secure_cookies: true,
            open_registration: true,
            mail: None,
            mail_limit: std::sync::Arc::new(crate::rate_limit::RateLimiter::new(
                5,
                std::time::Duration::from_secs(60 * 60),
            )),
            ocr: std::sync::Arc::new(crate::ocr::OcrService::disabled()),
            ocr_limit: std::sync::Arc::new(crate::rate_limit::RateLimiter::new(
                30,
                std::time::Duration::from_secs(60 * 60),
            )),
            scan_capture: None,
        }
    }

    pub fn from_config(pool: SqlitePool, config: &config::Config) -> Self {
        Self {
            trust_proxy: config.trust_proxy,
            secure_cookies: config.secure_cookies,
            open_registration: config.open_registration,
            ocr: std::sync::Arc::new(crate::ocr::OcrService::from_env()),
            scan_capture: crate::scans::ScanCapture::from_env().map(std::sync::Arc::new),
            ..Self::new(pool)
        }
    }

    pub fn with_mail(mut self, mail: crate::mail::Mailer) -> Self {
        self.mail = Some(std::sync::Arc::new(mail));
        self
    }

    pub fn with_scan_capture(mut self, capture: crate::scans::ScanCapture) -> Self {
        self.scan_capture = Some(std::sync::Arc::new(capture));
        self
    }

    pub fn with_ocr(mut self, ocr: crate::ocr::OcrService) -> Self {
        self.ocr = std::sync::Arc::new(ocr);
        self
    }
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
            .allow_headers([
                header::CONTENT_TYPE,
                header::HeaderName::from_static(auth::SPACE_HEADER),
                header::HeaderName::from_static(auth::CSRF_HEADER),
            ])
            // Session cookies are cross-origin in development (Vite on :5173).
            .allow_credentials(true),
        Err(_) => CorsLayer::new(),
    };

    let https = state.secure_cookies;
    let router = Router::new()
        .merge(routes::router())
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state);

    // With `embed-web`, unmatched routes serve the SPA (and its client-side routes).
    #[cfg(feature = "embed-web")]
    let router = router.fallback(static_assets::serve);

    router.layer(axum::middleware::from_fn(move |request, next| {
        security::headers(https, request, next)
    }))
}
