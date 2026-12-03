use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
};

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub id: String,
    pub category_id: String,
    pub category_name: String,
    pub monthly_limit: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetInput {
    pub monthly_limit: f64,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/budgets", get(list)).route(
        "/budgets/{category_id}",
        axum::routing::put(upsert).delete(remove),
    )
}

const SELECT: &str = "SELECT b.id, b.category_id, c.name AS category_name, b.monthly_limit \
     FROM budgets b JOIN categories c ON c.user_id = b.user_id AND c.id = b.category_id \
     WHERE b.user_id = ? ORDER BY c.name";

async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Budget>>> {
    let rows = sqlx::query_as::<_, Budget>(SELECT)
        .bind(&user.id)
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn upsert(
    State(state): State<AppState>,
    user: AuthUser,
    Path(category_id): Path<String>,
    Json(body): Json<BudgetInput>,
) -> AppResult<Json<Budget>> {
    if !body.monthly_limit.is_finite() || body.monthly_limit < 0.0 {
        return Err(AppError::validation(
            "monthlyLimit must be a non-negative number",
        ));
    }

    let category: Option<String> =
        sqlx::query_scalar("SELECT name FROM categories WHERE user_id = ? AND id = ?")
            .bind(&user.id)
            .bind(&category_id)
            .fetch_optional(&state.pool)
            .await?;
    if category.is_none() {
        return Err(AppError::validation(format!(
            "unknown category '{category_id}'"
        )));
    }

    sqlx::query(
        "INSERT INTO budgets (user_id, id, category_id, monthly_limit) VALUES (?, ?, ?, ?) \
         ON CONFLICT (user_id, category_id) DO UPDATE SET monthly_limit = excluded.monthly_limit",
    )
    .bind(&user.id)
    .bind(Uuid::new_v4().to_string())
    .bind(&category_id)
    .bind(body.monthly_limit)
    .execute(&state.pool)
    .await?;

    let budget =
        sqlx::query_as::<_, Budget>(AssertSqlSafe(format!("{SELECT} AND b.category_id = ?")))
            .bind(&user.id)
            .bind(&category_id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(budget))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(category_id): Path<String>,
) -> AppResult<StatusCode> {
    let result = sqlx::query("DELETE FROM budgets WHERE user_id = ? AND category_id = ?")
        .bind(&user.id)
        .bind(&category_id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("budget"));
    }
    Ok(StatusCode::NO_CONTENT)
}
