use std::sync::{Arc, LazyLock};

use axum::{
    Json, Router,
    extract::{FromRequestParts, Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

use crate::{
    AppState,
    auth::{
        self, AuthUser, EmailLink, SessionToken, SessionUser, check_password, clear_cookie,
        create_session, delete_session, hash_password, normalize_email, verify_password,
    },
    error::{AppError, AppResult},
    mail::{Mail, Mailer},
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
    /// Nothing but confirming the email works until that is done.
    pub needs_verification: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SignedIn {
    #[serde(flatten)]
    user: User,
    /// Must accompany every change made with the session cookie.
    csrf_token: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmailToken {
    token: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmailAddress {
    email: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordReset {
    token: String,
    password: String,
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
    /// Token of a group invite; required when sign-ups are by invitation.
    pub invite: Option<String>,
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
        .route("/auth/config", get(config))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/verify", post(verify_email))
        .route("/auth/verify/resend", post(resend_confirmation))
        .route("/auth/verify/email", post(change_unconfirmed_email))
        .route("/auth/password/forgot", post(forgot_password))
        .route("/auth/password/reset", post(reset_password))
        .route("/auth/me", get(me).patch(update_preferences))
}

fn with_cookie(mut response: Response, cookie: String) -> Response {
    if let Ok(value) = cookie.parse() {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

async fn load_user(state: &AppState, id: &str) -> AppResult<User> {
    sqlx::query_as::<_, User>(
        "SELECT id, email, currency, theme, display_name, \
         ? AND email_verified_at IS NULL AS needs_verification FROM users WHERE id = ?",
    )
    .bind(state.mail.is_some())
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("user"))
}

fn by_invitation() -> AppError {
    AppError::Forbidden("sign-ups are by invitation; ask for a new invite link")
}

async fn invite_is_free(pool: &SqlitePool, token_hash: Option<&str>) -> AppResult<bool> {
    let free: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM space_invites WHERE token_hash = ? AND used_at IS NULL \
         AND reserved_for IS NULL AND expires_at > ?",
    )
    .bind(token_hash)
    .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    .fetch_optional(pool)
    .await?;
    Ok(free.is_some())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PublicConfig {
    open_registration: bool,
    /// Whether forgotten passwords can be reset by email.
    sends_email: bool,
}

/// What the sign-up page needs to know before anyone is signed in.
async fn config(State(state): State<AppState>) -> Json<PublicConfig> {
    Json(PublicConfig {
        open_registration: state.open_registration,
        sends_email: state.mail.is_some(),
    })
}

async fn register(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<Registration>,
) -> AppResult<Response> {
    limit_auth(&state, &client)?;
    let currency = match body.currency.as_deref() {
        Some(symbol) => check_currency(symbol)?,
        None => "$",
    };
    // Before anything about the email, so a closed server reveals nothing.
    let invite = body.invite.as_deref().map(auth::hash_token);
    if !state.open_registration && !invite_is_free(&state.pool, invite.as_deref()).await? {
        return Err(by_invitation());
    }

    let mut tx = state.pool.begin().await?;
    let user_id = auth::create_user(&mut tx, &body.email, &body.password, currency).await?;
    if !state.open_registration {
        let held = sqlx::query(
            "UPDATE space_invites SET reserved_for = ? \
             WHERE token_hash = ? AND reserved_for IS NULL AND used_at IS NULL",
        )
        .bind(&user_id)
        .bind(&invite)
        .execute(&mut *tx)
        .await?;
        if held.rows_affected() == 0 {
            return Err(by_invitation());
        }
    }
    tx.commit().await?;

    if let Some(mailer) = state.mail.clone() {
        let token = auth::new_email_token(&state.pool, &user_id, EmailLink::Verify).await?;
        let email = load_user(&state, &user_id).await?.email;
        let mail = mailer.confirm_address(&email, &token);
        send_later(mailer, mail);
    }
    sign_in(&state, &user_id, StatusCode::CREATED).await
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

    sign_in(&state, &user_id, StatusCode::OK).await
}

async fn logout(State(state): State<AppState>, request: Request) -> AppResult<Response> {
    let (mut parts, _) = request.into_parts();
    // Whatever the cookie holds, it is cleared; only a live session needs ending.
    match SessionUser::from_request_parts(&mut parts, &state).await {
        Ok(_) => {
            if let Some(token) = SessionToken::from_parts(&parts) {
                delete_session(&state.pool, token.secret()).await?;
            }
        }
        Err(AppError::Unauthorized(_)) => {}
        Err(error) => return Err(error),
    }
    Ok(with_cookie(
        StatusCode::NO_CONTENT.into_response(),
        clear_cookie(),
    ))
}

fn mailer(state: &AppState) -> AppResult<Arc<Mailer>> {
    state
        .mail
        .clone()
        .ok_or_else(|| AppError::ServiceUnavailable("this server does not send email".into()))
}

fn limit_mail(state: &AppState, key: &str) -> AppResult<()> {
    state
        .mail_limit
        .check(key)
        .map_err(AppError::TooManyRequests)
}

/// Sends without making the caller wait, so a slow mail server cannot hold up a sign-up
/// or reveal, by how long the answer takes, whether an account exists.
fn send_later(mailer: Arc<Mailer>, mail: Mail) {
    tokio::spawn(async move {
        if let Err(error) = mailer.send(mail).await {
            tracing::error!(%error, "account email not sent");
        }
    });
}

async fn send_confirmation(state: &AppState, user_id: &str) -> AppResult<()> {
    let mailer = mailer(state)?;
    let token = auth::new_email_token(&state.pool, user_id, EmailLink::Verify).await?;
    let email = load_user(state, user_id).await?.email;
    mailer
        .send(mailer.confirm_address(&email, &token))
        .await
        .map_err(|error| {
            tracing::error!(%error, "confirmation email not sent");
            AppError::ServiceUnavailable(
                "the email could not be sent; try again in a few minutes".into(),
            )
        })
}

/// Confirms the address of the account that is signed in. Requiring the session means
/// opening a link in a message you did not ask for confirms nothing for a stranger who
/// signed up with your address.
async fn verify_email(
    State(state): State<AppState>,
    session: SessionUser,
    Json(body): Json<EmailToken>,
) -> AppResult<Json<User>> {
    if !session.verified {
        let mut tx = state.pool.begin().await?;
        let used = sqlx::query(
            "DELETE FROM email_tokens \
             WHERE token_hash = ? AND purpose = ? AND user_id = ? AND expires_at > ? \
             AND email = (SELECT email FROM users WHERE id = user_id)",
        )
        .bind(auth::hash_token(body.token.trim()))
        .bind(EmailLink::Verify.purpose())
        .bind(&session.id)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *tx)
        .await?;
        if used.rows_affected() == 0 {
            return Err(AppError::NotFound("confirmation link"));
        }
        auth::mark_verified(&mut tx, &session.id).await?;
        tx.commit().await?;
    }
    Ok(Json(load_user(&state, &session.id).await?))
}

async fn resend_confirmation(
    State(state): State<AppState>,
    session: SessionUser,
) -> AppResult<StatusCode> {
    if !session.verified {
        mailer(&state)?;
        limit_mail(&state, &session.id)?;
        send_confirmation(&state, &session.id).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Corrects a mistyped address, only until one is confirmed.
async fn change_unconfirmed_email(
    State(state): State<AppState>,
    session: SessionUser,
    Json(body): Json<EmailAddress>,
) -> AppResult<Json<User>> {
    if session.verified {
        return Err(AppError::Conflict("this email is already confirmed".into()));
    }
    let email = normalize_email(&body.email)?;
    mailer(&state)?;
    limit_mail(&state, &session.id)?;
    let changed = sqlx::query(
        "UPDATE users SET email = ? WHERE id = ? AND email_verified_at IS NULL \
         AND NOT EXISTS (SELECT 1 FROM users other WHERE other.email = ? AND other.id <> users.id)",
    )
    .bind(&email)
    .bind(&session.id)
    .bind(&email)
    .execute(&state.pool)
    .await?;
    if changed.rows_affected() == 0 {
        return Err(AppError::Conflict(
            "an account with this email already exists".into(),
        ));
    }
    send_confirmation(&state, &session.id).await?;
    Ok(Json(load_user(&state, &session.id).await?))
}

/// Answers the same, as fast, whether or not the account exists.
async fn forgot_password(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<EmailAddress>,
) -> AppResult<StatusCode> {
    let mailer = mailer(&state)?;
    let email = normalize_email(&body.email)?;
    limit_mail(&state, &format!("client:{}", client.0))?;
    tokio::spawn(async move {
        if let Err(error) = send_reset(&state, &mailer, &email).await {
            tracing::error!(%error, "password reset email not sent");
        }
    });
    Ok(StatusCode::ACCEPTED)
}

async fn send_reset(state: &AppState, mailer: &Mailer, email: &str) -> anyhow::Result<()> {
    let account: Option<(String, String)> =
        sqlx::query_as("SELECT id, email FROM users WHERE email = ?")
            .bind(email)
            .fetch_optional(&state.pool)
            .await?;
    let Some((id, email)) = account else {
        return Ok(());
    };
    // Quietly: an error here would tell a stranger that the account exists.
    if state.mail_limit.check(&id).is_err() {
        tracing::warn!("password reset email held back: too many for one account");
        return Ok(());
    }
    let token = auth::new_email_token(&state.pool, &id, EmailLink::Reset).await?;
    mailer.send(mailer.reset_password(&email, &token)).await
}

async fn reset_password(
    State(state): State<AppState>,
    Json(body): Json<PasswordReset>,
) -> AppResult<Response> {
    // A refused password leaves the link usable.
    check_password(&body.password)?;
    let claim = "token_hash = ? AND purpose = ? AND expires_at > ? \
                 AND email = (SELECT email FROM users WHERE id = user_id)";
    let token_hash = auth::hash_token(body.token.trim());
    let gone = || AppError::NotFound("reset link");
    // Before the deliberately slow hash, so made-up links cost the server nothing.
    let known: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT 1 FROM email_tokens WHERE {claim}"
    )))
    .bind(&token_hash)
    .bind(EmailLink::Reset.purpose())
    .bind(Utc::now().to_rfc3339())
    .fetch_optional(&state.pool)
    .await?;
    known.ok_or_else(gone)?;
    let password_hash = hash_password(&body.password)?;

    let mut tx = state.pool.begin().await?;
    let user_id: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "DELETE FROM email_tokens WHERE {claim} RETURNING user_id"
    )))
    .bind(&token_hash)
    .bind(EmailLink::Reset.purpose())
    .bind(Utc::now().to_rfc3339())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(gone)?;
    auth::replace_password(&mut tx, &user_id, &password_hash).await?;
    // Only someone reading that mailbox could get here.
    auth::mark_verified(&mut tx, &user_id).await?;
    tx.commit().await?;

    if let Some(mailer) = state.mail.clone() {
        let email = load_user(&state, &user_id).await?.email;
        let mail = mailer.password_changed(&email);
        send_later(mailer, mail);
    }
    sign_in(&state, &user_id, StatusCode::OK).await
}

/// Starts a session and answers with the account.
async fn sign_in(state: &AppState, user_id: &str, status: StatusCode) -> AppResult<Response> {
    let session = create_session(&state.pool, user_id, state.secure_cookies).await?;
    let body = SignedIn {
        user: load_user(state, user_id).await?,
        csrf_token: auth::csrf_token(&session.token),
    };
    Ok(with_cookie(
        (status, Json(body)).into_response(),
        session.cookie,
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

async fn me(State(state): State<AppState>, session: SessionUser) -> AppResult<Json<SignedIn>> {
    Ok(Json(SignedIn {
        user: load_user(&state, &session.id).await?,
        csrf_token: session.csrf_token,
    }))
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
    Ok(Json(load_user(&state, &user.id).await?))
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
