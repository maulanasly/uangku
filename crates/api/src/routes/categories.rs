use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, patch},
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    AppState,
    auth::Space,
    db,
    error::{AppError, AppResult},
};

#[derive(Debug, Serialize, FromRow)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub icon: String,
    /// `expense` or `income`; a transaction's type follows its category.
    pub kind: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCategory {
    pub id: Option<String>,
    pub name: String,
    pub icon: String,
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryPatch {
    pub name: Option<String>,
    pub icon: Option<String>,
    pub kind: Option<String>,
}

fn check_kind(value: &str) -> AppResult<String> {
    match value {
        "expense" | "income" => Ok(value.to_string()),
        _ => Err(AppError::validation("kind must be 'expense' or 'income'")),
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/categories", get(list).post(create))
        .route("/categories/{id}", patch(update).delete(remove))
}

fn clean(value: &str, field: &str) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::validation(format!("{field} must not be empty")));
    }
    Ok(value.to_string())
}

async fn fetch(
    conn: impl sqlx::SqliteExecutor<'_>,
    space_id: &str,
    id: &str,
) -> AppResult<Category> {
    sqlx::query_as::<_, Category>(
        "SELECT id, name, icon, kind FROM categories WHERE space_id = ? AND id = ?",
    )
    .bind(space_id)
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound("category"))
}

async fn list(State(state): State<AppState>, space: Space) -> AppResult<Json<Vec<Category>>> {
    let rows = sqlx::query_as::<_, Category>(
        "SELECT id, name, icon, kind FROM categories WHERE space_id = ? ORDER BY kind, name",
    )
    .bind(&space.id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn create(
    State(state): State<AppState>,
    space: Space,
    Json(body): Json<NewCategory>,
) -> AppResult<(StatusCode, Json<Category>)> {
    let id = match body.id {
        Some(id) => clean(&id, "id")?,
        None => Uuid::new_v4().to_string(),
    };
    let name = clean(&body.name, "name")?;
    let icon = clean(&body.icon, "icon")?;
    let kind = check_kind(body.kind.as_deref().unwrap_or("expense"))?;

    sqlx::query("INSERT INTO categories (space_id, id, name, icon, kind) VALUES (?, ?, ?, ?, ?)")
        .bind(&space.id)
        .bind(&id)
        .bind(&name)
        .bind(&icon)
        .bind(&kind)
        .execute(&state.pool)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(Category {
            id,
            name,
            icon,
            kind,
        }),
    ))
}

async fn update(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
    Json(body): Json<CategoryPatch>,
) -> AppResult<Json<Category>> {
    let mut tx = db::write(&state.pool).await?;
    let mut current = fetch(&mut *tx, &space.id, &id).await?;
    if let Some(name) = body.name {
        current.name = clean(&name, "name")?;
    }
    if let Some(icon) = body.icon {
        current.icon = clean(&icon, "icon")?;
    }
    if let Some(kind) = body.kind {
        current.kind = check_kind(&kind)?;
    }

    sqlx::query("UPDATE categories SET name = ?, icon = ?, kind = ? WHERE space_id = ? AND id = ?")
        .bind(&current.name)
        .bind(&current.icon)
        .bind(&current.kind)
        .bind(&space.id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    // Its transactions follow, so spending totals never include income or vice versa.
    sqlx::query("UPDATE transactions SET type = ? WHERE space_id = ? AND category = ?")
        .bind(&current.kind)
        .bind(&space.id)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(Json(current))
}

async fn remove(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    // Report this explicitly: the raw foreign-key error is opaque, and the fix
    // (move or delete the spending first) is worth spelling out.
    let in_use: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM transactions WHERE space_id = ? AND category = ? LIMIT 1",
    )
    .bind(&space.id)
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?;
    if in_use.is_some() {
        return Err(AppError::Conflict(
            "category is used by transactions; move or delete them first".into(),
        ));
    }

    let result = sqlx::query("DELETE FROM categories WHERE space_id = ? AND id = ?")
        .bind(&space.id)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("category"));
    }
    Ok(StatusCode::NO_CONTENT)
}
