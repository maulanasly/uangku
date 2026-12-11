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
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::{
    AppState,
    auth::{
        self, AuthUser, EmailLink, SessionToken, check_password, clear_cookie, create_session,
        delete_session, hash_password, normalize_email, verify_password,
    },
    db,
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
struct SignUp {
    email: String,
    /// Token of a group invite; required when sign-ups are by invitation.
    invite: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FinishSignUp {
    token: String,
    password: String,
    currency: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmailChange {
    email: String,
    /// The account's current one.
    password: String,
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
        .route("/auth/signup", post(sign_up))
        .route("/auth/signup/finish", post(finish_sign_up))
        .route("/auth/email", post(change_email))
        .route("/auth/email/confirm", post(confirm_email_change))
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
        "SELECT id, email, currency, theme, display_name FROM users WHERE id = ?",
    )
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
    /// Whether to sign up by email first, and forgotten passwords can be reset.
    sends_email: bool,
}

/// What the sign-up page needs to know before anyone is signed in.
async fn config(State(state): State<AppState>) -> Json<PublicConfig> {
    Json(PublicConfig {
        open_registration: state.open_registration,
        sends_email: state.mail.is_some(),
    })
}

/// With sign-ups by invitation, keeps the invite for the new account to accept.
async fn hold_invite(
    state: &AppState,
    conn: &mut SqliteConnection,
    user_id: &str,
    invite_hash: Option<&str>,
) -> AppResult<()> {
    if state.open_registration {
        return Ok(());
    }
    let held = sqlx::query(
        "UPDATE space_invites SET reserved_for = ? WHERE token_hash = ? \
         AND reserved_for IS NULL AND used_at IS NULL AND expires_at > ?",
    )
    .bind(user_id)
    .bind(invite_hash)
    .bind(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    .execute(conn)
    .await?;
    if held.rows_affected() == 0 {
        return Err(by_invitation());
    }
    Ok(())
}

/// Signing up in one step, for a server that sends no email.
async fn register(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<Registration>,
) -> AppResult<Response> {
    limit_auth(&state, &client)?;
    if state.mail.is_some() {
        return Err(AppError::Forbidden("sign up with your email address first"));
    }
    let currency = match body.currency.as_deref() {
        Some(symbol) => check_currency(symbol)?,
        None => "$",
    };
    // Before anything about the email, so a closed server reveals nothing.
    let invite = body.invite.as_deref().map(auth::hash_token);
    if !state.open_registration && !invite_is_free(&state.pool, invite.as_deref()).await? {
        return Err(by_invitation());
    }

    let mut tx = db::write(&state.pool).await?;
    let user_id = auth::create_user(&mut tx, &body.email, &body.password, currency).await?;
    hold_invite(&state, &mut tx, &user_id, invite.as_deref()).await?;
    tx.commit().await?;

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
    match AuthUser::from_request_parts(&mut parts, &state).await {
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

/// Runs without making the caller wait, so a slow mail server holds nobody up and the
/// time an answer takes reveals nothing.
fn in_background(
    what: &'static str,
    work: impl Future<Output = anyhow::Result<()>> + Send + 'static,
) {
    tokio::spawn(async move {
        if let Err(error) = work.await {
            tracing::error!(%error, what, "account email not sent");
        }
    });
}

fn send_later(mailer: Arc<Mailer>, mail: Mail) {
    in_background("notice", async move { mailer.send(mail).await });
}

/// Quietly, for background work: an error would tell a stranger an account exists.
fn too_many(state: &AppState, key: &str) -> bool {
    let held_back = state.mail_limit.check(key).is_err();
    if held_back {
        tracing::warn!("account email held back: too many for one address or account");
    }
    held_back
}

async fn account_with(pool: &SqlitePool, email: &str) -> sqlx::Result<Option<(String, String)>> {
    sqlx::query_as("SELECT id, email FROM users WHERE email = ?")
        .bind(email)
        .fetch_optional(pool)
        .await
}

/// First step of signing up when the server sends email. Answers the same, as fast,
/// whether or not the address has an account; the message says which.
async fn sign_up(
    State(state): State<AppState>,
    client: ClientKey,
    Json(body): Json<SignUp>,
) -> AppResult<StatusCode> {
    let mailer = mailer(&state)?;
    let email = normalize_email(&body.email)?;
    let invite = body.invite.as_deref().map(auth::hash_token);
    limit_mail(&state, &format!("client:{}", client.0))?;
    if !state.open_registration && !invite_is_free(&state.pool, invite.as_deref()).await? {
        return Err(by_invitation());
    }
    in_background("sign-up", async move {
        if too_many(&state, &format!("to:{email}")) {
            return Ok(());
        }
        let mail = if account_with(&state.pool, &email).await?.is_some() {
            mailer.already_registered(&email)
        } else {
            let token = auth::new_signup(&state.pool, &email, invite.as_deref()).await?;
            mailer.finish_sign_up(&email, &token)
        };
        mailer.send(mail).await
    });
    Ok(StatusCode::ACCEPTED)
}

/// Second step: whoever has the link reads that mailbox, so the account is theirs.
async fn finish_sign_up(
    State(state): State<AppState>,
    Json(body): Json<FinishSignUp>,
) -> AppResult<Response> {
    // A refused password leaves the link usable.
    check_password(&body.password)?;
    let currency = body.currency.as_deref().map_or(Ok("$"), check_currency)?;
    let mut tx = db::write(&state.pool).await?;
    let (email, invite): (String, Option<String>) = sqlx::query_as(
        "DELETE FROM signups WHERE token_hash = ? AND expires_at > ? \
         RETURNING email, invite_hash",
    )
    .bind(auth::hash_token(body.token.trim()))
    .bind(Utc::now().to_rfc3339())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound("sign-up link"))?;
    let user_id = auth::create_user(&mut tx, &email, &body.password, currency).await?;
    hold_invite(&state, &mut tx, &user_id, invite.as_deref()).await?;
    sqlx::query("DELETE FROM signups WHERE email = ?")
        .bind(&email)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    sign_in(&state, &user_id, StatusCode::CREATED).await
}

/// Asks to move the account to another address, which happens when the link sent there is
/// used. Says nothing about whether that address already has an account.
async fn change_email(
    State(state): State<AppState>,
    client: ClientKey,
    user: AuthUser,
    Json(body): Json<EmailChange>,
) -> AppResult<StatusCode> {
    let mailer = mailer(&state)?;
    let email = normalize_email(&body.email)?;
    // Someone at an unlocked browser must not be able to guess the password here.
    limit_auth(&state, &client)?;
    let password_hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
        .bind(&user.id)
        .fetch_one(&state.pool)
        .await?;
    if !verify_password(&body.password, &password_hash) {
        return Err(AppError::validation("that is not your password"));
    }
    if email == user.email {
        return Err(AppError::validation("that is already your email"));
    }
    limit_mail(&state, &user.id)?;
    in_background("email change", async move {
        mailer
            .send(mailer.change_requested(&user.email, &email))
            .await?;
        if too_many(&state, &format!("to:{email}")) {
            return Ok(());
        }
        let mail = if account_with(&state.pool, &email).await?.is_some() {
            mailer.already_registered(&email)
        } else {
            let token =
                auth::new_email_token(&state.pool, &user.id, EmailLink::Change, &email).await?;
            mailer.confirm_change(&email, &token)
        };
        mailer.send(mail).await
    });
    Ok(StatusCode::ACCEPTED)
}

/// Only for the account that asked, and signed in: otherwise opening a link in a message
/// you did not ask for would give a stranger's account your address.
async fn confirm_email_change(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<EmailToken>,
) -> AppResult<Json<User>> {
    let mut tx = db::write(&state.pool).await?;
    let email: String = sqlx::query_scalar(
        "DELETE FROM email_tokens \
         WHERE token_hash = ? AND purpose = ? AND user_id = ? AND expires_at > ? \
         RETURNING email",
    )
    .bind(auth::hash_token(body.token.trim()))
    .bind(EmailLink::Change.purpose())
    .bind(&user.id)
    .bind(Utc::now().to_rfc3339())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound("confirmation link"))?;
    // Someone may have signed up with it since; the column is unique.
    sqlx::query("UPDATE users SET email = ? WHERE id = ?")
        .bind(&email)
        .bind(&user.id)
        .execute(&mut *tx)
        .await
        .map_err(|error| match AppError::from(error) {
            AppError::Conflict(_) => {
                AppError::Conflict("this email now has its own account".into())
            }
            other => other,
        })?;
    // Links sent to the old address must not work any more.
    sqlx::query("DELETE FROM email_tokens WHERE user_id = ?")
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    if let Some(mailer) = state.mail.clone() {
        let mail = mailer.email_changed(&user.email, &email);
        send_later(mailer, mail);
    }
    Ok(Json(load_user(&state, &user.id).await?))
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
    in_background("password reset", async move {
        send_reset(&state, &mailer, &email).await
    });
    Ok(StatusCode::ACCEPTED)
}

async fn send_reset(state: &AppState, mailer: &Mailer, email: &str) -> anyhow::Result<()> {
    let Some((id, email)) = account_with(&state.pool, email).await? else {
        return Ok(());
    };
    if too_many(state, &id) {
        return Ok(());
    }
    let token = auth::new_email_token(&state.pool, &id, EmailLink::Reset, &email).await?;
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

    let mut tx = db::write(&state.pool).await?;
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

async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<SignedIn>> {
    Ok(Json(SignedIn {
        user: load_user(&state, &user.id).await?,
        csrf_token: user.csrf_token,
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
