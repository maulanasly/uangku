use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use chrono::{DateTime, Datelike, Duration, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow};

use crate::{
    AppState,
    auth::Space,
    error::{AppError, AppResult},
};

#[derive(Debug, Deserialize)]
pub struct SpendingQuery {
    pub from: String,
    pub to: String,
}

#[derive(Debug, FromRow)]
struct Bucket {
    bucket_key: String,
    amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingPoint {
    /// `YYYY-MM-DD` for daily buckets, `YYYY-MM` for monthly buckets.
    pub key: String,
    pub amount: f64,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CategorySpending {
    pub category: String,
    pub name: String,
    pub amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spending {
    pub from: String,
    pub to: String,
    pub total: f64,
    pub previous_total: f64,
    /// Income in the same range. Never part of `total`, which is spending only.
    pub received: f64,
    pub is_daily: bool,
    pub points: Vec<SpendingPoint>,
    pub categories: Vec<CategorySpending>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/analytics/spending", get(spending))
}

pub(crate) fn parse(value: &str, field: &str) -> AppResult<DateTime<Utc>> {
    let naive = NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::validation(format!("{field} must be a YYYY-MM-DD date")))?;
    Ok(naive
        .and_hms_opt(0, 0, 0)
        .expect("midnight is valid")
        .and_utc())
}

/// Same text form as stored transaction dates, so range bounds compare correctly.
pub(crate) fn rfc3339(dt: DateTime<Utc>) -> String {
    format(dt)
}

fn format(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(crate) fn normalize_range(params: &SpendingQuery) -> AppResult<(DateTime<Utc>, DateTime<Utc>)> {
    let start = parse(&params.from, "from")?;
    let last_day = parse(&params.to, "to")?;
    if last_day < start {
        return Err(AppError::validation("to must be on or after from"));
    }
    // Inclusive end: extend to the last millisecond of the `to` day.
    let end = last_day + Duration::days(1) - Duration::milliseconds(1);
    Ok((start, end))
}

async fn expense_total(
    state: &AppState,
    space_id: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> AppResult<f64> {
    type_total(state, space_id, "expense", from, to).await
}

async fn type_total(
    state: &AppState,
    space_id: &str,
    kind: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> AppResult<f64> {
    let sum: Option<f64> = sqlx::query_scalar(
        "SELECT SUM(amount) FROM transactions \
         WHERE space_id = ? AND type = ? AND date >= ? AND date <= ?",
    )
    .bind(space_id)
    .bind(kind)
    .bind(format(from))
    .bind(format(to))
    .fetch_one(&state.pool)
    .await?;
    Ok(sum.unwrap_or(0.0))
}

async fn spending(
    State(state): State<AppState>,
    space: Space,
    Query(params): Query<SpendingQuery>,
) -> AppResult<Json<Spending>> {
    let (from, to) = normalize_range(&params)?;
    let span = to - from + Duration::milliseconds(1);
    let previous_to = from - Duration::milliseconds(1);
    let previous_from = previous_to - span + Duration::milliseconds(1);

    // Ranges of 60 days or fewer are bucketed by day, matching the Flutter app's
    // `AnalyticsCalculator.dailyBucketThresholdDays`.
    let is_daily = span.num_days() <= 60;
    let expression = if is_daily {
        "substr(date, 1, 10)"
    } else {
        "substr(date, 1, 7)"
    };

    // `expression` is one of two string literals chosen above, never user input.
    let rows = sqlx::query_as::<_, Bucket>(AssertSqlSafe(format!(
        "SELECT {expression} AS bucket_key, SUM(amount) AS amount FROM transactions \
         WHERE space_id = ? AND type = 'expense' AND date >= ? AND date <= ? \
         GROUP BY bucket_key ORDER BY bucket_key"
    )))
    .bind(&space.id)
    .bind(format(from))
    .bind(format(to))
    .fetch_all(&state.pool)
    .await?;

    let categories = sqlx::query_as::<_, CategorySpending>(
        "SELECT t.category, COALESCE(c.name, t.category) AS name, SUM(t.amount) AS amount \
         FROM transactions t \
         LEFT JOIN categories c ON c.space_id = t.space_id AND c.id = t.category \
         WHERE t.space_id = ? AND t.type = 'expense' AND t.date >= ? AND t.date <= ? \
         GROUP BY t.category ORDER BY amount DESC",
    )
    .bind(&space.id)
    .bind(format(from))
    .bind(format(to))
    .fetch_all(&state.pool)
    .await?;

    let mut points = Vec::new();
    let by_key: std::collections::HashMap<&str, f64> = rows
        .iter()
        .map(|r| (r.bucket_key.as_str(), r.amount))
        .collect();

    if is_daily {
        let mut day = from.date_naive();
        let last = to.date_naive();
        while day <= last {
            let key = day.format("%Y-%m-%d").to_string();
            points.push(SpendingPoint {
                amount: by_key.get(key.as_str()).copied().unwrap_or(0.0),
                key,
            });
            day += Duration::days(1);
        }
    } else {
        let mut month = (from.year(), from.month());
        let last = (to.year(), to.month());
        while month.0 < last.0 || (month.0 == last.0 && month.1 <= last.1) {
            let key = format!("{:04}-{:02}", month.0, month.1);
            points.push(SpendingPoint {
                amount: by_key.get(key.as_str()).copied().unwrap_or(0.0),
                key,
            });
            month = if month.1 == 12 {
                (month.0 + 1, 1)
            } else {
                (month.0, month.1 + 1)
            };
        }
    }

    let total: f64 = points.iter().map(|p| p.amount).sum();

    Ok(Json(Spending {
        from: from.date_naive().format("%Y-%m-%d").to_string(),
        to: params.to.trim().to_string(),
        total,
        previous_total: expense_total(&state, &space.id, previous_from, previous_to).await?,
        received: type_total(&state, &space.id, "income", from, to).await?,
        is_daily,
        points,
        categories,
    }))
}
