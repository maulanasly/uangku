use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug)]
pub enum AppError {
    Unauthorized(String),
    Forbidden(&'static str),
    /// Signed in, but the email address is not confirmed yet.
    EmailUnverified,
    /// The request does not prove it came from the app's own page.
    Csrf,
    ServiceUnavailable(String),
    BadGateway(String),
    UnsupportedMediaType(String),
    TooManyRequests(u64),
    NotFound(&'static str),
    Validation(String),
    Conflict(String),
    Internal(anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }
}

/// For the command line; HTTP responses are built in `into_response`.
impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized(m)
            | Self::ServiceUnavailable(m)
            | Self::BadGateway(m)
            | Self::UnsupportedMediaType(m)
            | Self::Validation(m)
            | Self::Conflict(m) => f.write_str(m),
            Self::Forbidden(m) => f.write_str(m),
            Self::EmailUnverified => f.write_str("email not confirmed"),
            Self::Csrf => f.write_str("csrf token missing or wrong"),
            Self::TooManyRequests(_) => f.write_str("too many attempts"),
            Self::NotFound(what) => write!(f, "{what} not found"),
            Self::Internal(e) => write!(f, "{e}"),
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &err {
            if db.is_foreign_key_violation() {
                return Self::Conflict("operation violates a reference constraint".into());
            }
            if db.is_unique_violation() {
                return Self::Conflict("a record with this identifier already exists".into());
            }
        }
        Self::Internal(err.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let retry_after = match &self {
            Self::TooManyRequests(seconds) => Some(*seconds),
            _ => None,
        };
        let (status, code, message) = match self {
            Self::Unauthorized(message) => (StatusCode::UNAUTHORIZED, "unauthorized", message),
            Self::Forbidden(message) => (StatusCode::FORBIDDEN, "forbidden", message.to_string()),
            Self::EmailUnverified => (
                StatusCode::FORBIDDEN,
                "email_unverified",
                "confirm your email address first".to_string(),
            ),
            Self::Csrf => (
                StatusCode::FORBIDDEN,
                "csrf",
                "this page is out of date; reload it and try again".to_string(),
            ),
            Self::UnsupportedMediaType(message) => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                message,
            ),
            Self::ServiceUnavailable(message) => {
                (StatusCode::SERVICE_UNAVAILABLE, "unavailable", message)
            }
            Self::BadGateway(detail) => {
                // Provider detail is useful in logs, not to clients.
                tracing::warn!(%detail, "OCR provider failed");
                (
                    StatusCode::BAD_GATEWAY,
                    "upstream_failed",
                    "the OCR provider failed; try again or enter the transaction by hand"
                        .to_string(),
                )
            }
            Self::TooManyRequests(_) => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "too many attempts; try again later".to_string(),
            ),
            Self::NotFound(what) => (
                StatusCode::NOT_FOUND,
                "not_found",
                format!("{what} not found"),
            ),
            Self::Validation(message) => (StatusCode::UNPROCESSABLE_ENTITY, "validation", message),
            Self::Conflict(message) => (StatusCode::CONFLICT, "conflict", message),
            Self::Internal(err) => {
                tracing::error!(error = ?err, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal server error".to_string(),
                )
            }
        };
        let mut response = (
            status,
            Json(json!({ "error": { "code": code, "message": message } })),
        )
            .into_response();
        if let Some(seconds) = retry_after
            && let Ok(value) = seconds.to_string().parse()
        {
            response
                .headers_mut()
                .insert(axum::http::header::RETRY_AFTER, value);
        }
        response
    }
}
