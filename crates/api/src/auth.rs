use std::fmt;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    extract::FromRequestParts,
    http::{Method, header, request::Parts},
};
use chrono::{Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::{SqliteConnection, SqlitePool};

use crate::{AppState, error::AppError};

/// Default category ids, matching the Flutter app's seeded categories, with their kind.
pub const DEFAULT_CATEGORIES: [(&str, &str, &str, &str); 3] = [
    ("cat_food", "Food & Dining", "restaurant", "expense"),
    (
        "cat_transport",
        "Transportation",
        "directions_car",
        "expense",
    ),
    ("cat_salary", "Salary", "payments", "income"),
];

const SESSION_COOKIE: &str = "uangku_session";
const SESSION_DAYS: i64 = 30;
pub const MIN_PASSWORD_LEN: usize = 10;
const MAX_PASSWORD_LEN: usize = 256;

/// A signed-in account with a confirmed email.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: String,
    pub email: String,
}

impl fmt::Display for AuthUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.email)
    }
}

pub fn normalize_email(email: &str) -> Result<String, AppError> {
    let email = email.trim().to_lowercase();
    let valid = email.len() >= 3
        && email.len() <= 254
        && email.matches('@').count() == 1
        && !email.starts_with('@')
        && !email.ends_with('@')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email.split('@').nth(1).is_some_and(|d| d.contains('.'));
    if !valid {
        return Err(AppError::validation("email is not valid"));
    }
    Ok(email)
}

pub fn check_password(password: &str) -> Result<(), AppError> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::validation(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        )));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::validation("password is too long"));
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|err| AppError::Internal(anyhow::anyhow!("password hashing failed: {err}")))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// 256 random bits, so storing only a SHA-256 digest is enough.
pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("operating system RNG is available");
    hex::encode(bytes)
}

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub async fn seed_categories(
    conn: &mut SqliteConnection,
    space_id: &str,
) -> Result<(), sqlx::Error> {
    for (id, name, icon, kind) in DEFAULT_CATEGORIES {
        sqlx::query(
            "INSERT INTO categories (space_id, id, name, icon, kind) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(space_id)
        .bind(id)
        .bind(name)
        .bind(icon)
        .bind(kind)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Creates an account with its personal space and default categories. Its email is not
/// confirmed yet.
pub async fn create_user(
    conn: &mut SqliteConnection,
    email: &str,
    password: &str,
    currency: &str,
) -> Result<String, AppError> {
    let email = normalize_email(email)?;
    check_password(password)?;
    let password_hash = hash_password(password)?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&mut *conn)
        .await?;
    if exists.is_some() {
        return Err(AppError::Conflict(
            "an account with this email already exists".into(),
        ));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, created_at, currency) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&email)
    .bind(&password_hash)
    .bind(&now)
    .bind(currency)
    .execute(&mut *conn)
    .await?;
    // The personal space shares the account's id.
    sqlx::query("INSERT INTO spaces (id, personal_of, created_at) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(&id)
        .bind(&now)
        .execute(&mut *conn)
        .await?;
    seed_categories(conn, &id).await?;
    Ok(id)
}

/// Replaces a password, ends every session, and cancels links already sent by email.
pub async fn replace_password(
    conn: &mut SqliteConnection,
    user_id: &str,
    password_hash: &str,
) -> Result<(), sqlx::Error> {
    for statement in [
        "DELETE FROM sessions WHERE user_id = ?",
        "DELETE FROM email_tokens WHERE user_id = ?",
    ] {
        sqlx::query(statement)
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(password_hash)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn mark_verified(conn: &mut SqliteConnection, user_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET email_verified_at = COALESCE(email_verified_at, ?) WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
pub enum EmailLink {
    Verify,
    Reset,
}

impl EmailLink {
    pub fn purpose(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::Reset => "reset",
        }
    }

    fn lasts(self) -> Duration {
        match self {
            Self::Verify => Duration::hours(24),
            Self::Reset => Duration::hours(1),
        }
    }
}

/// The secret for a link to the account's current address; only its hash is kept.
pub async fn new_email_token(
    pool: &SqlitePool,
    user_id: &str,
    link: EmailLink,
) -> Result<String, sqlx::Error> {
    let token = new_token();
    let now = Utc::now();
    sqlx::query("DELETE FROM email_tokens WHERE expires_at < ?")
        .bind(now.to_rfc3339())
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO email_tokens (token_hash, user_id, purpose, email, expires_at) \
         SELECT ?, id, ?, email, ? FROM users WHERE id = ?",
    )
    .bind(hash_token(&token))
    .bind(link.purpose())
    .bind((now + link.lasts()).to_rfc3339())
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(token)
}

/// Replaces a password and signs the account out everywhere.
pub async fn set_password(pool: &SqlitePool, email: &str, password: &str) -> Result<(), AppError> {
    let email = normalize_email(email)?;
    check_password(password)?;
    let password_hash = hash_password(password)?;
    let mut tx = pool.begin().await?;
    let id: String = sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound("account"))?;
    replace_password(&mut tx, &id, &password_hash).await?;
    tx.commit().await?;
    Ok(())
}

pub struct NewSession {
    pub token: String,
    pub cookie: String,
}

pub async fn create_session(
    pool: &SqlitePool,
    user_id: &str,
    secure_cookie: bool,
) -> Result<NewSession, sqlx::Error> {
    let token = new_token();
    let now = Utc::now();
    let expires = now + Duration::days(SESSION_DAYS);
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)",
    )
    .bind(hash_token(&token))
    .bind(user_id)
    .bind(now.to_rfc3339())
    .bind(expires.to_rfc3339())
    .execute(pool)
    .await?;

    let cookie = format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={};{}",
        SESSION_DAYS * 24 * 60 * 60,
        if secure_cookie { " Secure" } else { "" }
    );
    Ok(NewSession { token, cookie })
}

pub async fn delete_session(pool: &SqlitePool, token: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(hash_token(token))
        .execute(pool)
        .await?;
    Ok(())
}

pub fn clear_cookie() -> String {
    format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
}

/// Header proving a change came from the app's own page.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// The value [`CSRF_HEADER`] must carry for a session. Derived from the session's secret,
/// so there is nothing to store, and only a page that can read our answers can learn it.
pub fn csrf_token(session_token: &str) -> String {
    hash_token(&format!("csrf:{session_token}"))
}

/// Where the session token came from. Browsers attach cookies to requests other sites
/// start; nothing but our own code sets `Authorization`.
pub enum SessionToken {
    Bearer(String),
    Cookie(String),
}

impl SessionToken {
    pub fn from_parts(parts: &Parts) -> Option<Self> {
        if let Some(value) = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        {
            let token = value.trim();
            if !token.is_empty() {
                return Some(Self::Bearer(token.to_string()));
            }
        }

        parts
            .headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|pair| pair.trim().strip_prefix(&format!("{SESSION_COOKIE}=")))
            .next()
            .map(|token| Self::Cookie(token.to_string()))
    }

    pub fn secret(&self) -> &str {
        match self {
            Self::Bearer(token) | Self::Cookie(token) => token,
        }
    }
}

/// A signed-in account, whose email may not be confirmed yet. Only for the handful of
/// endpoints that get someone from there to a confirmed account; everything else takes
/// [`AuthUser`] or [`Space`].
///
/// Every extractor builds on this one, so it is also the one place that checks
/// [`CSRF_HEADER`] on requests that change something.
#[derive(Debug, Clone)]
pub struct SessionUser {
    pub id: String,
    pub email: String,
    pub verified: bool,
    pub csrf_token: String,
}

impl FromRequestParts<AppState> for SessionUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = SessionToken::from_parts(parts)
            .ok_or_else(|| AppError::Unauthorized("authentication required".into()))?;
        let (id, email, verified): (String, String, bool) = sqlx::query_as(
            "SELECT u.id, u.email, u.email_verified_at IS NOT NULL \
             FROM sessions s JOIN users u ON u.id = s.user_id \
             WHERE s.token_hash = ? AND s.expires_at > ?",
        )
        .bind(hash_token(token.secret()))
        .bind(Utc::now().to_rfc3339())
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| AppError::Unauthorized("session is invalid or expired".into()))?;

        let csrf_token = csrf_token(token.secret());
        let reads = matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
        if !reads && matches!(token, SessionToken::Cookie(_)) {
            let sent = parts.headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok());
            if sent != Some(csrf_token.as_str()) {
                return Err(AppError::Csrf);
            }
        }
        Ok(Self {
            id,
            email,
            verified,
            csrf_token,
        })
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let session = SessionUser::from_request_parts(parts, state).await?;
        // Without email there is no way to confirm an address, so nobody is asked to.
        if state.mail.is_some() && !session.verified {
            return Err(AppError::EmailUnverified);
        }
        Ok(Self {
            id: session.id,
            email: session.email,
        })
    }
}

/// What other members see for `users u`: the chosen name, or the part of the email
/// before the @. The address itself is never shown.
pub const NAME_OF_USER: &str =
    "COALESCE(NULLIF(u.display_name, ''), substr(u.email, 1, instr(u.email, '@') - 1))";

/// Header naming the space a request reads or writes.
pub const SPACE_HEADER: &str = "x-space-id";

/// The space a request is about, which the caller is known to belong to.
///
/// This is the only check on who may see a space's records: handlers scope every query
/// by `id` and need no check of their own. Without the header it is the caller's
/// personal space, whose id is their account id.
#[derive(Debug, Clone)]
pub struct Space {
    pub id: String,
    pub user: AuthUser,
}

impl FromRequestParts<AppState> for Space {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        let Some(requested) = parts.headers.get(SPACE_HEADER) else {
            return Ok(Self {
                id: user.id.clone(),
                user,
            });
        };
        let id = requested
            .to_str()
            .map_err(|_| AppError::NotFound("group"))?
            .to_string();
        if id != user.id {
            let member: Option<i64> = sqlx::query_scalar(
                "SELECT 1 FROM space_members WHERE space_id = ? AND user_id = ?",
            )
            .bind(&id)
            .bind(&user.id)
            .fetch_optional(&state.pool)
            .await?;
            // The same answer whether the group exists or not.
            member.ok_or(AppError::NotFound("group"))?;
        }
        Ok(Self { id, user })
    }
}
