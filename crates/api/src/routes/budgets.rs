use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow};
use uuid::Uuid;

use crate::{
    AppState,
    auth::Space,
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

#[derive(Debug, Deserialize)]
pub struct BudgetQuery {
    /// `YYYY-MM`; the budget in force for that month. Defaults to the current UTC month.
    pub month: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/budgets", get(list)).route(
        "/budgets/{category_id}",
        axum::routing::put(upsert).delete(remove),
    )
}

fn current_month() -> String {
    let now = Utc::now();
    format!("{:04}-{:02}", now.year(), now.month())
}

fn validate_month(month: &str) -> AppResult<String> {
    let bytes = month.as_bytes();
    let shape_ok = bytes.len() == 7
        && bytes[4] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..].iter().all(u8::is_ascii_digit);
    let month_number: u32 = if shape_ok {
        month[5..].parse().unwrap_or(0)
    } else {
        0
    };
    if !shape_ok || !(1..=12).contains(&month_number) {
        return Err(AppError::validation("month must be YYYY-MM"));
    }
    Ok(month.to_string())
}

fn month_of(query: &BudgetQuery) -> AppResult<String> {
    match query.month.as_deref().map(str::trim) {
        Some(month) if !month.is_empty() => validate_month(month),
        _ => Ok(current_month()),
    }
}

/// The limit in force for `month` is the newest version at or before it; tombstones
/// (`monthly_limit IS NULL`) hide the row but keep earlier months intact.
const SELECT: &str = "SELECT id, category_id, category_name, monthly_limit FROM ( \
         SELECT b.id, b.category_id, c.name AS category_name, b.monthly_limit, \
                ROW_NUMBER() OVER ( \
                    PARTITION BY b.category_id ORDER BY b.effective_month DESC \
                ) AS rn \
         FROM budgets b \
         JOIN categories c ON c.space_id = b.space_id AND c.id = b.category_id \
         WHERE b.space_id = ? AND b.effective_month <= ? AND c.kind = 'expense' \
     ) \
     WHERE rn = 1 AND monthly_limit IS NOT NULL \
     ORDER BY category_name";

async fn list(
    State(state): State<AppState>,
    space: Space,
    Query(query): Query<BudgetQuery>,
) -> AppResult<Json<Vec<Budget>>> {
    let month = month_of(&query)?;
    let rows = sqlx::query_as::<_, Budget>(AssertSqlSafe(SELECT.to_string()))
        .bind(&space.id)
        .bind(&month)
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

/// Budgets cap spending, so only spending categories take one.
async fn category_name(state: &AppState, space_id: &str, category_id: &str) -> AppResult<String> {
    let (name, kind): (String, String) =
        sqlx::query_as("SELECT name, kind FROM categories WHERE space_id = ? AND id = ?")
            .bind(space_id)
            .bind(category_id)
            .fetch_optional(&state.pool)
            .await?
            .ok_or_else(|| AppError::validation(format!("unknown category '{category_id}'")))?;
    if kind != "expense" {
        return Err(AppError::validation(format!(
            "{name} is an income category; budgets apply to spending categories"
        )));
    }
    Ok(name)
}

async fn upsert(
    State(state): State<AppState>,
    space: Space,
    Path(category_id): Path<String>,
    Query(query): Query<BudgetQuery>,
    Json(body): Json<BudgetInput>,
) -> AppResult<Json<Budget>> {
    let month = month_of(&query)?;
    if !body.monthly_limit.is_finite() || body.monthly_limit < 0.0 {
        return Err(AppError::validation(
            "monthlyLimit must be a non-negative number",
        ));
    }
    category_name(&state, &space.id, &category_id).await?;

    sqlx::query(
        "INSERT INTO budgets (space_id, id, category_id, effective_month, monthly_limit) \
         VALUES (?, ?, ?, ?, ?) \
         ON CONFLICT (space_id, category_id, effective_month) \
         DO UPDATE SET monthly_limit = excluded.monthly_limit",
    )
    .bind(&space.id)
    .bind(Uuid::new_v4().to_string())
    .bind(&category_id)
    .bind(&month)
    .bind(body.monthly_limit)
    .execute(&state.pool)
    .await?;

    let rows = sqlx::query_as::<_, Budget>(AssertSqlSafe(SELECT.to_string()))
        .bind(&space.id)
        .bind(&month)
        .fetch_all(&state.pool)
        .await?;
    let budget = rows
        .into_iter()
        .find(|b| b.category_id == category_id)
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("budget not visible after write")))?;
    Ok(Json(budget))
}

/// Stops the budget from `month` onward without touching earlier months.
async fn remove(
    State(state): State<AppState>,
    space: Space,
    Path(category_id): Path<String>,
    Query(query): Query<BudgetQuery>,
) -> AppResult<StatusCode> {
    let month = month_of(&query)?;
    category_name(&state, &space.id, &category_id).await?;

    // Nothing in force for this month means nothing to remove.
    let in_force = sqlx::query_as::<_, Budget>(AssertSqlSafe(SELECT.to_string()))
        .bind(&space.id)
        .bind(&month)
        .fetch_all(&state.pool)
        .await?
        .into_iter()
        .any(|b| b.category_id == category_id);
    if !in_force {
        return Err(AppError::NotFound("budget"));
    }

    sqlx::query(
        "INSERT INTO budgets (space_id, id, category_id, effective_month, monthly_limit) \
         VALUES (?, ?, ?, ?, NULL) \
         ON CONFLICT (space_id, category_id, effective_month) \
         DO UPDATE SET monthly_limit = NULL",
    )
    .bind(&space.id)
    .bind(Uuid::new_v4().to_string())
    .bind(&category_id)
    .bind(&month)
    .execute(&state.pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}
