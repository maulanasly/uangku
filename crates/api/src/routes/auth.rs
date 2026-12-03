use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub email: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub email: String,
    pub password: String,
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
        .route("/auth/me", get(me))
}

fn with_cookie(mut response: Response, cookie: String) -> Response {
    if let Ok(value) = cookie.parse() {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

async fn register(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<Credentials>,
) -> AppResult<Response> {
    limit_auth(&state, &client)?;
    let email = normalize_email(&body.email)?;
    check_password(&body.password)?;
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
    sqlx::query("INSERT INTO users (id, email, password_hash, created_at) VALUES (?, ?, ?, ?)")
        .bind(&user_id)
        .bind(&email)
        .bind(&password_hash)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *tx)
        .await?;
    auth::seed_categories(&mut tx, &user_id).await?;
    tx.commit().await?;

    let session = create_session(&state.pool, &user_id).await?;
    let body = Json(User { id: user_id, email });
    Ok(with_cookie(
        (StatusCode::CREATED, body).into_response(),
        session.cookie,
    ))
}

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

    // Verify against a dummy hash when the account is missing so that response
    // timing does not reveal which emails are registered.
    let Some((user_id, password_hash)) = row else {
        let _ = verify_password(&body.password, DUMMY_HASH);
        return Err(AppError::Unauthorized("invalid email or password".into()));
    };
    if !verify_password(&body.password, &password_hash) {
        return Err(AppError::Unauthorized("invalid email or password".into()));
    }

    let session = create_session(&state.pool, &user_id).await?;
    let body = Json(User { id: user_id, email });
    Ok(with_cookie(
        (StatusCode::OK, body).into_response(),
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

async fn me(user: AuthUser) -> Json<User> {
    Json(User {
        id: user.id,
        email: user.email,
    })
}

/// Argon2id hash of a value nobody can supply, used to equalise login timing.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZS1kdW1teS1zYWx0$USq1G3c8Hh0kG3k0m8Yt1sXwT5QdQ0mS9d0p5n2oV6I";
