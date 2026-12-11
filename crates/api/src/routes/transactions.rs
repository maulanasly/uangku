use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::{
    AppState,
    auth::Space,
    db,
    error::{AppError, AppResult},
    scans,
};

const DEFAULT_LIMIT: i64 = 100;
const MAX_LIMIT: i64 = 500;

#[derive(Debug, FromRow)]
struct TransactionRow {
    id: String,
    date: String,
    amount: f64,
    category: String,
    merchant: String,
    note: String,
    receipt_image_path: Option<String>,
    kind: String,
    added_by: Option<String>,
    version: i64,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TransactionItem {
    pub id: String,
    pub transaction_id: String,
    pub name: String,
    pub quantity: f64,
    pub unit_price: Option<f64>,
    pub weight: Option<f64>,
    /// The printed line total, before `discount`.
    pub total: f64,
    pub discount: f64,
    pub position: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: String,
    pub date: String,
    pub amount: f64,
    pub category: String,
    pub merchant: String,
    pub note: String,
    pub receipt_image_path: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    /// Name of whoever added it; null once their account is gone.
    pub added_by: Option<String>,
    /// Grows with every edit; see [`TransactionPatch::version`].
    pub version: i64,
    pub items: Vec<TransactionItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemInput {
    pub name: String,
    #[serde(default = "one")]
    pub quantity: f64,
    pub unit_price: Option<f64>,
    pub weight: Option<f64>,
    pub total: f64,
    /// Taken off this line; it cost `total - discount`.
    #[serde(default)]
    pub discount: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransactionInput {
    pub id: Option<String>,
    pub date: String,
    pub amount: f64,
    pub category: String,
    #[serde(default)]
    pub merchant: String,
    #[serde(default)]
    pub note: String,
    pub receipt_image_path: Option<String>,
    /// Optional: the type follows the category, and a conflicting one is rejected.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub items: Vec<ItemInput>,
    /// The receipt scan this transaction was saved from, if it was kept for training.
    pub scan_id: Option<String>,
    /// The user confirmed the saved values match the receipt.
    #[serde(default)]
    pub scan_verified: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransactionPatch {
    pub date: Option<String>,
    pub amount: Option<f64>,
    pub category: Option<String>,
    pub merchant: Option<String>,
    pub note: Option<String>,
    pub receipt_image_path: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub items: Option<Vec<ItemInput>>,
    /// The version being edited. If someone saved another since, the edit is refused
    /// instead of undoing theirs.
    pub version: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub search: Option<String>,
    pub category: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub sort: Option<String>,
    pub direction: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

fn one() -> f64 {
    1.0
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/transactions", get(list).post(create))
        .route("/transactions/summary", get(summary))
        .route("/transactions/similar", get(similar))
        .route("/transactions/{id}", get(show).patch(update).delete(remove))
}

struct Valid {
    date: String,
    amount: f64,
    category: String,
    merchant: String,
    note: String,
    receipt_image_path: Option<String>,
    kind: String,
    items: Vec<ItemInput>,
}

fn money(value: f64, field: &str) -> AppResult<f64> {
    if !value.is_finite() || value < 0.0 {
        return Err(AppError::validation(format!(
            "{field} must be a non-negative number"
        )));
    }
    Ok(value)
}

fn normalize_date(value: &str) -> AppResult<String> {
    let parsed = DateTime::parse_from_rfc3339(value.trim())
        .map_err(|_| AppError::validation("date must be an RFC 3339 timestamp"))?;
    Ok(parsed
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn validate(mut v: Valid) -> AppResult<Valid> {
    v.date = normalize_date(&v.date)?;
    money(v.amount, "amount")?;
    if v.category.trim().is_empty() {
        return Err(AppError::validation("category must not be empty"));
    }
    if v.kind != "expense" && v.kind != "income" {
        return Err(AppError::validation("type must be 'expense' or 'income'"));
    }
    for item in &mut v.items {
        item.name = item.name.trim().to_string();
        if item.name.is_empty() {
            return Err(AppError::validation("item name must not be empty"));
        }
        if !item.quantity.is_finite() || item.quantity <= 0.0 {
            return Err(AppError::validation(
                "item quantity must be greater than zero",
            ));
        }
        money(item.total, "item total")?;
        money(item.discount, "item discount")?;
        if item.discount > item.total {
            return Err(AppError::validation(
                "item discount must not be more than its total",
            ));
        }
        if let Some(price) = item.unit_price {
            money(price, "item unitPrice")?;
        }
        if let Some(weight) = item.weight {
            money(weight, "item weight")?;
        }
    }
    Ok(v)
}

/// Returns the transaction type for `id`: the category's kind. A requested type
/// that disagrees is rejected, so spending totals never include income.
async fn category_kind(
    conn: &mut SqliteConnection,
    space_id: &str,
    id: &str,
    requested: Option<&str>,
) -> AppResult<String> {
    let found: Option<(String, String)> =
        sqlx::query_as("SELECT name, kind FROM categories WHERE space_id = ? AND id = ?")
            .bind(space_id)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let (name, kind) =
        found.ok_or_else(|| AppError::validation(format!("unknown category '{id}'")))?;
    match requested {
        Some(requested) if requested != kind => Err(AppError::validation(format!(
            "type must be '{kind}' for {name}, which is a {} category",
            if kind == "income" {
                "income"
            } else {
                "spending"
            }
        ))),
        _ => Ok(kind),
    }
}

async fn insert_items(
    conn: &mut SqliteConnection,
    space_id: &str,
    transaction_id: &str,
    items: &[ItemInput],
) -> AppResult<()> {
    for (position, item) in items.iter().enumerate() {
        sqlx::query(
            "INSERT INTO transaction_items \
             (space_id, id, transaction_id, name, quantity, unit_price, weight, total, discount, position) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(space_id)
        .bind(Uuid::new_v4().to_string())
        .bind(transaction_id)
        .bind(&item.name)
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(item.weight)
        .bind(item.total)
        .bind(item.discount)
        .bind(position as i64)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The name follows `auth::NAME_OF_USER`.
macro_rules! row_columns {
    () => {
        "id, date, amount, category, merchant, note, receipt_image_path, type AS kind, version, \
         (SELECT COALESCE(NULLIF(u.display_name, ''), substr(u.email, 1, instr(u.email, '@') - 1)) \
          FROM users u WHERE u.id = created_by) AS added_by"
    };
}

async fn load_items(
    pool: &SqlitePool,
    space_id: &str,
    ids: &[String],
) -> AppResult<HashMap<String, Vec<TransactionItem>>> {
    let mut grouped: HashMap<String, Vec<TransactionItem>> = HashMap::new();
    if ids.is_empty() {
        return Ok(grouped);
    }
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT id, transaction_id, name, quantity, unit_price, weight, total, discount, position \
         FROM transaction_items WHERE space_id = ",
    );
    qb.push_bind(space_id.to_string());
    qb.push(" AND transaction_id IN (");
    let mut separated = qb.separated(", ");
    for id in ids {
        separated.push_bind(id.clone());
    }
    separated.push_unseparated(") ORDER BY position ASC");

    let items = qb
        .build_query_as::<TransactionItem>()
        .fetch_all(pool)
        .await?;
    for item in items {
        grouped
            .entry(item.transaction_id.clone())
            .or_default()
            .push(item);
    }
    Ok(grouped)
}

fn assemble(row: TransactionRow, items: Vec<TransactionItem>) -> Transaction {
    Transaction {
        id: row.id,
        date: row.date,
        amount: row.amount,
        category: row.category,
        merchant: row.merchant,
        note: row.note,
        receipt_image_path: row.receipt_image_path,
        kind: row.kind,
        added_by: row.added_by,
        version: row.version,
        items,
    }
}

async fn fetch_row(
    conn: impl sqlx::SqliteExecutor<'_>,
    space_id: &str,
    id: &str,
) -> AppResult<TransactionRow> {
    sqlx::query_as::<_, TransactionRow>(concat!(
        "SELECT ",
        row_columns!(),
        " FROM transactions WHERE space_id = ? AND id = ?"
    ))
    .bind(space_id)
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound("transaction"))
}

pub(crate) async fn fetch(pool: &SqlitePool, space_id: &str, id: &str) -> AppResult<Transaction> {
    let row = fetch_row(pool, space_id, id).await?;
    let mut items = load_items(pool, space_id, std::slice::from_ref(&row.id)).await?;
    let items = items.remove(&row.id).unwrap_or_default();
    Ok(assemble(row, items))
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// The filters a list and its summary share, so the two always describe the same rows.
fn push_filters(qb: &mut QueryBuilder<Sqlite>, params: &ListQuery) -> AppResult<()> {
    if let Some(search) = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{}%", escape_like(&search.to_lowercase()));
        qb.push(" AND (lower(merchant) LIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR lower(note) LIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some(category) = &params.category {
        qb.push(" AND category = ").push_bind(category.clone());
    }
    if let Some(kind) = &params.kind {
        if kind != "expense" && kind != "income" {
            return Err(AppError::validation("type must be 'expense' or 'income'"));
        }
        qb.push(" AND type = ").push_bind(kind.clone());
    }
    Ok(())
}

async fn list(
    State(state): State<AppState>,
    space: Space,
    Query(params): Query<ListQuery>,
) -> AppResult<Json<Vec<Transaction>>> {
    let mut qb = QueryBuilder::<Sqlite>::new(concat!(
        "SELECT ",
        row_columns!(),
        " FROM transactions WHERE space_id = "
    ));
    qb.push_bind(space.id.clone());
    push_filters(&mut qb, &params)?;

    let column = match params.sort.as_deref().unwrap_or("date") {
        "date" => "date",
        "amount" => "amount",
        _ => return Err(AppError::validation("sort must be 'date' or 'amount'")),
    };
    let direction = match params.direction.as_deref().unwrap_or("desc") {
        "asc" => "ASC",
        "desc" => "DESC",
        _ => return Err(AppError::validation("direction must be 'asc' or 'desc'")),
    };
    qb.push(format!(" ORDER BY {column} {direction}, id ASC"));

    let limit = params.limit.unwrap_or(DEFAULT_LIMIT);
    let offset = params.offset.unwrap_or(0);
    if !(1..=MAX_LIMIT).contains(&limit) || offset < 0 {
        return Err(AppError::validation(format!(
            "limit must be between 1 and {MAX_LIMIT} and offset must not be negative"
        )));
    }
    qb.push(" LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let rows = qb
        .build_query_as::<TransactionRow>()
        .fetch_all(&state.pool)
        .await?;
    let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
    let mut items = load_items(&state.pool, &space.id, &ids).await?;

    Ok(Json(
        rows.into_iter()
            .map(|row| {
                let own = items.remove(&row.id).unwrap_or_default();
                assemble(row, own)
            })
            .collect(),
    ))
}

#[derive(Debug, Deserialize)]
pub struct Offset {
    /// Minutes the reader's clock is ahead of UTC, so months are their months.
    pub utc_offset: Option<i32>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct MonthSummary {
    /// `YYYY-MM`.
    pub month: String,
    pub count: i64,
    pub spent: f64,
    pub received: f64,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub count: i64,
    pub spent: f64,
    pub received: f64,
    /// Newest first.
    pub months: Vec<MonthSummary>,
}

/// Totals over every matching transaction, however many pages the list takes.
async fn summary(
    State(state): State<AppState>,
    space: Space,
    Query(params): Query<ListQuery>,
    Query(offset): Query<Offset>,
) -> AppResult<Json<Summary>> {
    let minutes = offset.utc_offset.unwrap_or(0);
    if minutes.abs() > 14 * 60 {
        return Err(AppError::validation("utc_offset is out of range"));
    }
    let mut qb = QueryBuilder::<Sqlite>::new("SELECT strftime('%Y-%m', date, ");
    qb.push_bind(format!("{minutes:+} minutes"));
    qb.push(
        ") AS month, COUNT(*) AS count, \
         SUM(CASE WHEN type = 'income' THEN 0.0 ELSE amount END) AS spent, \
         SUM(CASE WHEN type = 'income' THEN amount ELSE 0.0 END) AS received \
         FROM transactions WHERE space_id = ",
    );
    qb.push_bind(space.id.clone());
    push_filters(&mut qb, &params)?;
    qb.push(" GROUP BY month ORDER BY month DESC");
    let months = qb
        .build_query_as::<MonthSummary>()
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(Summary {
        count: months.iter().map(|m| m.count).sum(),
        spent: months.iter().map(|m| m.spent).sum(),
        received: months.iter().map(|m| m.received).sum(),
        months,
    }))
}

#[derive(Debug, Deserialize)]
pub struct SimilarQuery {
    pub date: String,
    pub amount: f64,
}

/// Transactions that may be the one about to be saved: the same amount within half a
/// day. The shop is not compared, since a second scan often reads it differently.
async fn similar(
    State(state): State<AppState>,
    space: Space,
    Query(params): Query<SimilarQuery>,
) -> AppResult<Json<Vec<Transaction>>> {
    let date = DateTime::parse_from_rfc3339(&normalize_date(&params.date)?)
        .expect("normalized dates parse")
        .with_timezone(&Utc);
    let bound = |hours| {
        (date + chrono::Duration::hours(hours)).to_rfc3339_opts(SecondsFormat::Millis, true)
    };
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM transactions WHERE space_id = ? AND date >= ? AND date <= ? \
         AND abs(amount - ?) < 0.005 ORDER BY date DESC LIMIT 5",
    )
    .bind(&space.id)
    .bind(bound(-12))
    .bind(bound(12))
    .bind(params.amount)
    .fetch_all(&state.pool)
    .await?;
    let mut out = Vec::new();
    for id in ids {
        out.push(fetch(&state.pool, &space.id, &id).await?);
    }
    Ok(Json(out))
}

async fn show(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
) -> AppResult<Json<Transaction>> {
    Ok(Json(fetch(&state.pool, &space.id, &id).await?))
}

async fn create(
    State(state): State<AppState>,
    space: Space,
    Json(body): Json<TransactionInput>,
) -> AppResult<(StatusCode, Json<Transaction>)> {
    let mut tx = db::write(&state.pool).await?;
    let id = insert(&mut tx, &space, body).await?;
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(fetch(&state.pool, &space.id, &id).await?),
    ))
}

/// Validates and inserts a transaction with its items inside the caller's database
/// transaction, so other writes (shopping list checkout) can commit with it atomically.
pub(crate) async fn insert(
    conn: &mut SqliteConnection,
    space: &Space,
    body: TransactionInput,
) -> AppResult<String> {
    let space_id = space.id.as_str();
    let id = match body.id.as_deref().map(str::trim) {
        Some("") => return Err(AppError::validation("id must not be empty")),
        Some(id) => id.to_string(),
        None => Uuid::new_v4().to_string(),
    };
    let requested = body.kind.clone();
    let mut valid = validate(Valid {
        date: body.date,
        amount: body.amount,
        category: body.category,
        merchant: body.merchant.trim().to_string(),
        note: body.note.trim().to_string(),
        receipt_image_path: body.receipt_image_path,
        kind: requested.clone().unwrap_or_else(|| "expense".into()),
        items: body.items,
    })?;
    valid.kind = category_kind(conn, space_id, &valid.category, requested.as_deref()).await?;
    sqlx::query(
        "INSERT INTO transactions \
         (space_id, id, date, amount, category, merchant, note, receipt_image_path, type, created_by) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(space_id)
    .bind(&id)
    .bind(&valid.date)
    .bind(valid.amount)
    .bind(&valid.category)
    .bind(&valid.merchant)
    .bind(&valid.note)
    .bind(&valid.receipt_image_path)
    .bind(&valid.kind)
    .bind(&space.user.id)
    .execute(&mut *conn)
    .await?;
    insert_items(conn, space_id, &id, &valid.items).await?;
    if let Some(scan_id) = body.scan_id.as_deref().filter(|s| !s.is_empty())
        && !scans::link(conn, space, scan_id, &id, body.scan_verified).await?
    {
        // A stale or foreign id must not block saving the transaction.
        tracing::warn!(scan = %scan_id, "receipt scan not found or already linked");
    }
    Ok(id)
}

async fn update(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
    Json(body): Json<TransactionPatch>,
) -> AppResult<Json<Transaction>> {
    let mut tx = db::write(&state.pool).await?;
    let current = fetch_row(&mut *tx, &space.id, &id).await?;
    if body.version.is_some_and(|v| v != current.version) {
        return Err(AppError::Stale);
    }

    let replace_items = body.items.is_some();
    let items = body.items.unwrap_or_default();
    let requested = body.kind.clone();
    let mut valid = validate(Valid {
        date: body.date.unwrap_or(current.date),
        amount: body.amount.unwrap_or(current.amount),
        category: body.category.unwrap_or(current.category),
        merchant: body
            .merchant
            .map(|m| m.trim().to_string())
            .unwrap_or(current.merchant),
        note: body
            .note
            .map(|n| n.trim().to_string())
            .unwrap_or(current.note),
        receipt_image_path: body.receipt_image_path.or(current.receipt_image_path),
        kind: requested.clone().unwrap_or(current.kind),
        items,
    })?;

    // Moving a transaction to another category moves it to that category's type.
    valid.kind = category_kind(&mut tx, &space.id, &valid.category, requested.as_deref()).await?;
    sqlx::query(
        "UPDATE transactions SET date = ?, amount = ?, category = ?, merchant = ?, \
         note = ?, receipt_image_path = ?, type = ?, version = version + 1 \
         WHERE space_id = ? AND id = ?",
    )
    .bind(&valid.date)
    .bind(valid.amount)
    .bind(&valid.category)
    .bind(&valid.merchant)
    .bind(&valid.note)
    .bind(&valid.receipt_image_path)
    .bind(&valid.kind)
    .bind(&space.id)
    .bind(&id)
    .execute(&mut *tx)
    .await?;
    if replace_items {
        sqlx::query("DELETE FROM transaction_items WHERE space_id = ? AND transaction_id = ?")
            .bind(&space.id)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        insert_items(&mut tx, &space.id, &id, &valid.items).await?;
    }
    tx.commit().await?;

    Ok(Json(fetch(&state.pool, &space.id, &id).await?))
}

async fn remove(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let result = sqlx::query("DELETE FROM transactions WHERE space_id = ? AND id = ?")
        .bind(&space.id)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("transaction"));
    }
    Ok(StatusCode::NO_CONTENT)
}
