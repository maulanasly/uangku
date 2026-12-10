use std::sync::LazyLock;

use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{
        self, AuthUser, check_password, clear_cookie, create_session, delete_session,
        hash_password, normalize_email, token_from_parts, verify_password,
    },
    error::{AppError, AppResult},
    rate_limit::ClientKey,
};

/// Same symbols the Flutter app offers (`PreferencesService.supportedSymbols`).
pub const CURRENCIES: [&str; 5] = ["$", "Rp", "€", "£", "¥"];
pub const THEMES: [&str; 3] = ["system", "light", "dark"];

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub email: String,
    pub currency: String,
    pub theme: String,
    /// Shown to other members of a group; empty uses the start of the email.
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub email: String,
    pub password: String,
    /// One of [`CURRENCIES`]; the column default (`$`) applies when absent.
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreferencesPatch {
    pub currency: Option<String>,
    pub theme: Option<String>,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
}

fn limit_auth(state: &AppState, client: &ClientKey) -> AppResult<()> {
    state
        .auth_limit
        .check(&client.0)
        .map_err(AppError::TooManyRequests)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me).patch(update_preferences))
}

fn with_cookie(mut response: Response, cookie: String) -> Response {
    if let Ok(value) = cookie.parse() {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

async fn load_user(pool: &SqlitePool, id: &str) -> AppResult<User> {
    sqlx::query_as::<_, User>(
        "SELECT id, email, currency, theme, display_name FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::NotFound("user"))
}

async fn register(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<Registration>,
) -> AppResult<Response> {
    limit_auth(&state, &client)?;
    let email = normalize_email(&body.email)?;
    check_password(&body.password)?;
    let currency = match body.currency.as_deref() {
        Some(symbol) => check_currency(symbol)?,
        None => "$",
    };
    let password_hash = hash_password(&body.password)?;
    let user_id = Uuid::new_v4().to_string();

    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&state.pool)
        .await?;
    if exists.is_some() {
        return Err(AppError::Conflict(
            "an account with this email already exists".into(),
        ));
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, created_at, currency) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&user_id)
    .bind(&email)
    .bind(&password_hash)
    .bind(Utc::now().to_rfc3339())
    .bind(currency)
    .execute(&mut *tx)
    .await?;
    // The personal space shares the account's id.
    sqlx::query("INSERT INTO spaces (id, personal_of, created_at) VALUES (?, ?, ?)")
        .bind(&user_id)
        .bind(&user_id)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *tx)
        .await?;
    auth::seed_categories(&mut tx, &user_id).await?;
    tx.commit().await?;

    let session = create_session(&state.pool, &user_id, state.secure_cookies).await?;
    let user = load_user(&state.pool, &user_id).await?;
    Ok(with_cookie(
        (StatusCode::CREATED, Json(user)).into_response(),
        session.cookie,
    ))
}

/// A real Argon2id hash, verified when the email is unknown so the response
/// takes as long as a wrong password and does not reveal which emails exist.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    hash_password("uangku-timing-equaliser").expect("hashing a constant cannot fail")
});

async fn login(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<Credentials>,
) -> AppResult<Response> {
    limit_auth(&state, &client)?;
    let email = normalize_email(&body.email)?;

    let row: Option<(String, String)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE email = ?")
            .bind(&email)
            .fetch_optional(&state.pool)
            .await?;

    let Some((user_id, password_hash)) = row else {
        let _ = verify_password(&body.password, &DUMMY_HASH);
        return Err(AppError::Unauthorized("invalid email or password".into()));
    };
    if !verify_password(&body.password, &password_hash) {
        return Err(AppError::Unauthorized("invalid email or password".into()));
    }

    let session = create_session(&state.pool, &user_id, state.secure_cookies).await?;
    let user = load_user(&state.pool, &user_id).await?;
    Ok(with_cookie(
        (StatusCode::OK, Json(user)).into_response(),
        session.cookie,
    ))
}

async fn logout(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> AppResult<Response> {
    let parts = {
        let mut request = axum::http::Request::new(());
        *request.headers_mut() = headers;
        let (parts, _) = request.into_parts();
        parts
    };
    if let Some(token) = token_from_parts(&parts) {
        delete_session(&state.pool, &token).await?;
    }
    Ok(with_cookie(
        StatusCode::NO_CONTENT.into_response(),
        clear_cookie(),
    ))
}

pub(crate) fn check_currency(symbol: &str) -> AppResult<&'static str> {
    CURRENCIES
        .iter()
        .find(|c| **c == symbol)
        .copied()
        .ok_or_else(|| {
            AppError::validation(format!("currency must be one of {}", CURRENCIES.join(" ")))
        })
}

async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<User>> {
    Ok(Json(load_user(&state.pool, &user.id).await?))
}

async fn update_preferences(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PreferencesPatch>,
) -> AppResult<Json<User>> {
    if let Some(currency) = &body.currency {
        check_currency(currency)?;
        sqlx::query("UPDATE users SET currency = ? WHERE id = ?")
            .bind(currency)
            .bind(&user.id)
            .execute(&state.pool)
            .await?;
    }
    if let Some(theme) = &body.theme {
        if !THEMES.contains(&theme.as_str()) {
            return Err(AppError::validation("theme must be system, light, or dark"));
        }
        sqlx::query("UPDATE users SET theme = ? WHERE id = ?")
            .bind(theme)
            .bind(&user.id)
            .execute(&state.pool)
            .await?;
    }
    if let Some(name) = &body.display_name {
        let name = name.trim();
        if name.chars().count() > 40 {
            return Err(AppError::validation("name must be at most 40 characters"));
        }
        sqlx::query("UPDATE users SET display_name = ? WHERE id = ?")
            .bind(name)
            .bind(&user.id)
            .execute(&state.pool)
            .await?;
    }
    Ok(Json(load_user(&state.pool, &user.id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummy_hash_is_a_real_argon2_hash() {
        assert!(DUMMY_HASH.starts_with("$argon2id$"));
        assert!(verify_password("uangku-timing-equaliser", &DUMMY_HASH));
        assert!(!verify_password("anything else", &DUMMY_HASH));
    }
}
