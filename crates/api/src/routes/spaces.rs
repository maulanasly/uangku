//! Groups: spaces several accounts share, and the invites to join them (ADR-0010).
//!
//! Who may read or write a space's records is decided in one place, the
//! [`Space`](crate::auth::Space) extractor. This module manages the groups themselves.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get, post},
};
use chrono::{Duration, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::{
    AppState,
    auth::{AuthUser, NAME_OF_USER, hash_token, new_token, seed_categories},
    db,
    error::{AppError, AppResult},
    routes::auth::check_currency,
};

const MAX_NAME: usize = 60;
const MAX_MEMBERS: i64 = 30;
const MAX_OPEN_INVITES: i64 = 20;
const INVITE_DAYS: i64 = 7;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/spaces", get(list).post(create))
        .route("/spaces/{id}", get(show).patch(update).delete(remove))
        .route("/spaces/{id}/owner", post(hand_over))
        .route("/spaces/{id}/members/{user_id}", delete(remove_member))
        .route("/spaces/{id}/invites", post(invite))
        .route("/spaces/{id}/invites/{invite_id}", delete(cancel_invite))
        .route("/invites/preview", post(preview))
        .route("/invites/accept", post(accept))
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SpaceSummary {
    pub id: String,
    pub personal: bool,
    pub name: String,
    /// Null for the personal space, which uses the account's currency.
    pub currency: Option<String>,
    pub role: String,
    pub member_count: i64,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub user_id: String,
    pub name: String,
    pub role: String,
    pub joined_at: String,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    pub id: String,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceDetail {
    #[serde(flatten)]
    pub summary: SpaceSummary,
    pub members: Vec<Member>,
    /// Unused, unexpired invites. Empty for anyone but the owner.
    pub invites: Vec<Invite>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewSpace {
    pub name: String,
    pub currency: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpacePatch {
    pub name: Option<String>,
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HandOver {
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Token {
    pub token: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewInvite {
    pub id: String,
    /// Shown once; only its hash is stored.
    pub token: String,
    pub expires_at: String,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub space_id: String,
    pub name: String,
    pub invited_by: Option<String>,
    pub already_member: bool,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn clean_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(AppError::validation(format!(
            "a group name must be 1 to {MAX_NAME} characters"
        )));
    }
    Ok(name.to_string())
}

/// The caller's role, or `404` for a group they are not in, so ids cannot be probed.
async fn role(pool: &SqlitePool, user: &AuthUser, space_id: &str) -> AppResult<String> {
    sqlx::query_scalar("SELECT role FROM space_members WHERE space_id = ? AND user_id = ?")
        .bind(space_id)
        .bind(&user.id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound("group"))
}

async fn owner_only(pool: &SqlitePool, user: &AuthUser, space_id: &str) -> AppResult<()> {
    if role(pool, user, space_id).await? != "owner" {
        return Err(AppError::Forbidden("only the group's owner can do that"));
    }
    Ok(())
}

async fn all(pool: &SqlitePool, user: &AuthUser) -> AppResult<Vec<SpaceSummary>> {
    Ok(sqlx::query_as::<_, SpaceSummary>(
        "SELECT s.id, s.personal_of IS NOT NULL AS personal, s.name, s.currency, \
         COALESCE(m.role, 'owner') AS role, \
         (SELECT COUNT(*) FROM space_members x WHERE x.space_id = s.id) AS member_count \
         FROM spaces s \
         LEFT JOIN space_members m ON m.space_id = s.id AND m.user_id = ?1 \
         WHERE s.personal_of = ?1 OR m.user_id IS NOT NULL \
         ORDER BY s.personal_of IS NULL, lower(s.name), s.id",
    )
    .bind(&user.id)
    .fetch_all(pool)
    .await?)
}

async fn detail(pool: &SqlitePool, user: &AuthUser, id: &str) -> AppResult<SpaceDetail> {
    let mine = role(pool, user, id).await?;
    let summary = all(pool, user)
        .await?
        .into_iter()
        .find(|s| s.id == id)
        .ok_or(AppError::NotFound("group"))?;
    let members = sqlx::query_as::<_, Member>(sqlx::AssertSqlSafe(format!(
        "SELECT m.user_id, {NAME_OF_USER} AS name, m.role, m.joined_at \
         FROM space_members m JOIN users u ON u.id = m.user_id \
         WHERE m.space_id = ? ORDER BY m.role DESC, m.joined_at"
    )))
    .bind(id)
    .fetch_all(pool)
    .await?;
    let invites = if mine == "owner" {
        sqlx::query_as::<_, Invite>(
            "SELECT id, created_at, expires_at FROM space_invites \
             WHERE space_id = ? AND used_at IS NULL AND expires_at > ? ORDER BY created_at",
        )
        .bind(id)
        .bind(now())
        .fetch_all(pool)
        .await?
    } else {
        Vec::new()
    };
    Ok(SpaceDetail {
        summary,
        members,
        invites,
    })
}

async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<SpaceSummary>>> {
    Ok(Json(all(&state.pool, &user).await?))
}

async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<SpaceDetail>> {
    Ok(Json(detail(&state.pool, &user, &id).await?))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<NewSpace>,
) -> AppResult<(StatusCode, Json<SpaceDetail>)> {
    let name = clean_name(&body.name)?;
    let currency = check_currency(&body.currency)?;
    let id = Uuid::new_v4().to_string();
    let mut tx = db::write(&state.pool).await?;
    sqlx::query("INSERT INTO spaces (id, name, currency, created_at) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(&name)
        .bind(currency)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO space_members (space_id, user_id, role, joined_at) VALUES (?, ?, 'owner', ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    seed_categories(&mut tx, &id).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(detail(&state.pool, &user, &id).await?),
    ))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(body): Json<SpacePatch>,
) -> AppResult<Json<SpaceDetail>> {
    owner_only(&state.pool, &user, &id).await?;
    let name = body.name.as_deref().map(clean_name).transpose()?;
    let currency = body.currency.as_deref().map(check_currency).transpose()?;
    sqlx::query(
        "UPDATE spaces SET name = COALESCE(?, name), currency = COALESCE(?, currency) WHERE id = ?",
    )
    .bind(name)
    .bind(currency)
    .bind(&id)
    .execute(&state.pool)
    .await?;
    Ok(Json(detail(&state.pool, &user, &id).await?))
}

/// Deletes the group with every transaction, list, and budget in it.
async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    owner_only(&state.pool, &user, &id).await?;
    let mut tx = db::write(&state.pool).await?;
    // Transactions refer to categories without cascading, so they go first.
    sqlx::query("DELETE FROM transactions WHERE space_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM spaces WHERE id = ? AND personal_of IS NULL")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn hand_over(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(body): Json<HandOver>,
) -> AppResult<Json<SpaceDetail>> {
    owner_only(&state.pool, &user, &id).await?;
    if body.user_id == user.id {
        return Err(AppError::validation("you already own this group"));
    }
    let mut tx = db::write(&state.pool).await?;
    // Old owner first: a group has exactly one, also when this is asked for twice at once.
    let stepped_down = sqlx::query(
        "UPDATE space_members SET role = 'member' \
         WHERE space_id = ? AND user_id = ? AND role = 'owner'",
    )
    .bind(&id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;
    if stepped_down.rows_affected() == 0 {
        return Err(AppError::Forbidden("only the group's owner can do that"));
    }
    let moved =
        sqlx::query("UPDATE space_members SET role = 'owner' WHERE space_id = ? AND user_id = ?")
            .bind(&id)
            .bind(&body.user_id)
            .execute(&mut *tx)
            .await?;
    if moved.rows_affected() == 0 {
        return Err(AppError::NotFound("member"));
    }
    tx.commit().await?;
    Ok(Json(detail(&state.pool, &user, &id).await?))
}

/// The owner removes someone, or a member leaves. What they added stays.
async fn remove_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, member)): Path<(String, String)>,
) -> AppResult<StatusCode> {
    let mine = role(&state.pool, &user, &id).await?;
    if member == user.id && mine == "owner" {
        return Err(AppError::Conflict(
            "the owner cannot leave; make someone else the owner, or delete the group".into(),
        ));
    }
    if member != user.id && mine != "owner" {
        return Err(AppError::Forbidden("only the group's owner can do that"));
    }
    // Not if they were made the owner a moment ago: a group always has one.
    let result = sqlx::query(
        "DELETE FROM space_members WHERE space_id = ? AND user_id = ? AND role <> 'owner'",
    )
    .bind(&id)
    .bind(&member)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("member"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<(StatusCode, Json<NewInvite>)> {
    owner_only(&state.pool, &user, &id).await?;
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM space_invites \
         WHERE space_id = ? AND used_at IS NULL AND expires_at > ?",
    )
    .bind(&id)
    .bind(now())
    .fetch_one(&state.pool)
    .await?;
    if open >= MAX_OPEN_INVITES {
        return Err(AppError::Conflict(
            "too many unused invites; cancel one first".into(),
        ));
    }
    let token = new_token();
    let invite_id = Uuid::new_v4().to_string();
    let expires_at =
        (Utc::now() + Duration::days(INVITE_DAYS)).to_rfc3339_opts(SecondsFormat::Millis, true);
    sqlx::query(
        "INSERT INTO space_invites (id, space_id, token_hash, created_by, created_at, expires_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&invite_id)
    .bind(&id)
    .bind(hash_token(&token))
    .bind(&user.id)
    .bind(now())
    .bind(&expires_at)
    .execute(&state.pool)
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(NewInvite {
            id: invite_id,
            token,
            expires_at,
        }),
    ))
}

async fn cancel_invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path((id, invite_id)): Path<(String, String)>,
) -> AppResult<StatusCode> {
    owner_only(&state.pool, &user, &id).await?;
    let result =
        sqlx::query("DELETE FROM space_invites WHERE space_id = ? AND id = ? AND used_at IS NULL")
            .bind(&id)
            .bind(&invite_id)
            .execute(&state.pool)
            .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("invite"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn find_invite(state: &AppState, user: &AuthUser, token: &str) -> AppResult<Preview> {
    sqlx::query_as::<_, Preview>(sqlx::AssertSqlSafe(format!(
        "SELECT s.id AS space_id, s.name, \
         (SELECT {NAME_OF_USER} FROM users u WHERE u.id = i.created_by) AS invited_by, \
         EXISTS (SELECT 1 FROM space_members m \
                 WHERE m.space_id = s.id AND m.user_id = ?) AS already_member \
         FROM space_invites i JOIN spaces s ON s.id = i.space_id \
         WHERE i.token_hash = ? AND i.used_at IS NULL AND i.expires_at > ? \
         AND (i.reserved_for IS NULL OR i.reserved_for = ?)"
    )))
    .bind(&user.id)
    .bind(hash_token(token.trim()))
    .bind(now())
    .bind(&user.id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("invite"))
}

async fn preview(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<Token>,
) -> AppResult<Json<Preview>> {
    Ok(Json(find_invite(&state, &user, &body.token).await?))
}

async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<Token>,
) -> AppResult<Json<SpaceDetail>> {
    let invite = find_invite(&state, &user, &body.token).await?;
    // Someone already in the group leaves the invite for the person it was meant for.
    if invite.already_member {
        return Ok(Json(detail(&state.pool, &user, &invite.space_id).await?));
    }
    let mut tx = db::write(&state.pool).await?;
    // Claimed in the same statement that checks it, so a link works for one person.
    let claimed = sqlx::query(
        "UPDATE space_invites SET used_at = ?1 \
         WHERE token_hash = ?2 AND used_at IS NULL AND expires_at > ?1 \
         AND (reserved_for IS NULL OR reserved_for = ?3)",
    )
    .bind(now())
    .bind(hash_token(body.token.trim()))
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;
    if claimed.rows_affected() == 0 {
        return Err(AppError::NotFound("invite"));
    }
    let members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM space_members WHERE space_id = ?")
        .bind(&invite.space_id)
        .fetch_one(&mut *tx)
        .await?;
    if members >= MAX_MEMBERS {
        return Err(AppError::Conflict("this group is full".into()));
    }
    sqlx::query(
        "INSERT INTO space_members (space_id, user_id, role, joined_at) \
         VALUES (?, ?, 'member', ?)",
    )
    .bind(&invite.space_id)
    .bind(&user.id)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(detail(&state.pool, &user, &invite.space_id).await?))
}
