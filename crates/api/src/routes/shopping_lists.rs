//! Shopping lists: plan a trip, tick items off, then turn the checked items into one
//! expense. Ported from the Flutter `ShoppingListDetailScreen`; the checkout is a
//! single database transaction here instead of separate writes.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, patch, post},
};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::{
    AppState,
    auth::Space,
    db,
    error::{AppError, AppResult},
    routes::transactions::{self, Transaction, TransactionInput},
};

const MAX_NAME: usize = 200;
const MAX_ITEMS_PER_REQUEST: usize = 200;

/// Shared select for list summaries; a macro so queries stay compile-time literals
/// (sqlx rejects runtime-built SQL strings).
macro_rules! summary_select {
    () => {
        "SELECT l.id, l.name, l.date, l.completed, \
     COUNT(i.id) AS item_count, \
     COALESCE(SUM(i.checked), 0) AS checked_count, \
     COALESCE(SUM(i.total), 0.0) AS estimated_total \
     FROM shopping_lists l \
     LEFT JOIN shopping_list_items i ON i.space_id = l.space_id AND i.list_id = l.id \
     WHERE l.space_id = ?"
    };
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ListSummary {
    pub id: String,
    pub name: String,
    pub date: String,
    pub completed: bool,
    pub item_count: i64,
    pub checked_count: i64,
    pub estimated_total: f64,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ListItem {
    pub id: String,
    pub name: String,
    pub quantity: f64,
    pub unit_price: Option<f64>,
    pub total: f64,
    pub checked: bool,
    pub position: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListDetail {
    #[serde(flatten)]
    pub summary: ListSummary,
    pub items: Vec<ListItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemInput {
    pub name: String,
    #[serde(default = "one")]
    pub quantity: f64,
    pub unit_price: Option<f64>,
    /// Used when there is no unit price (a scanned line with only a total).
    pub total: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewList {
    pub name: String,
    #[serde(default)]
    pub items: Vec<ItemInput>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListPatch {
    pub name: Option<String>,
    pub completed: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewItems {
    pub items: Vec<ItemInput>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemPatch {
    pub name: Option<String>,
    pub quantity: Option<f64>,
    /// `null` clears the price; absent leaves it unchanged.
    #[serde(default, deserialize_with = "present")]
    pub unit_price: Option<Option<f64>>,
    pub total: Option<f64>,
    pub checked: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Checkout {
    /// The items bought; they are removed from the list with the expense saved.
    pub item_ids: Vec<String>,
    pub transaction: TransactionInput,
}

#[derive(Debug, Serialize)]
pub struct CheckoutResult {
    pub transaction: Transaction,
    pub list: ListDetail,
}

fn one() -> f64 {
    1.0
}

/// Distinguishes an explicit `null` from a missing field.
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::<f64>::deserialize(d).map(Some)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/shopping-lists", get(list).post(create))
        .route(
            "/shopping-lists/{id}",
            get(show).patch(update).delete(remove),
        )
        .route("/shopping-lists/{id}/items", post(add_items))
        .route(
            "/shopping-lists/{id}/items/{item_id}",
            patch(update_item).delete(remove_item),
        )
        .route("/shopping-lists/{id}/checkout", post(checkout))
}

fn clean_name(value: &str, field: &str) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::validation(format!("{field} must not be empty")));
    }
    if value.chars().count() > MAX_NAME {
        return Err(AppError::validation(format!(
            "{field} must be at most {MAX_NAME} characters"
        )));
    }
    Ok(value.to_string())
}

fn non_negative(value: f64, field: &str) -> AppResult<f64> {
    if !value.is_finite() || value < 0.0 {
        return Err(AppError::validation(format!(
            "{field} must be a non-negative number"
        )));
    }
    Ok(value)
}

fn quantity(value: f64) -> AppResult<f64> {
    if !value.is_finite() || value <= 0.0 {
        return Err(AppError::validation("quantity must be greater than zero"));
    }
    Ok(value)
}

/// A priced line costs quantity × unit price; an unpriced one keeps its own total.
fn line_total(quantity: f64, unit_price: Option<f64>, total: Option<f64>) -> f64 {
    match unit_price {
        Some(price) => price * quantity,
        None => total.unwrap_or(0.0),
    }
}

struct ValidItem {
    name: String,
    quantity: f64,
    unit_price: Option<f64>,
    total: f64,
}

fn validate_item(item: ItemInput) -> AppResult<ValidItem> {
    let name = clean_name(&item.name, "item name")?;
    let quantity = quantity(item.quantity)?;
    let unit_price = item
        .unit_price
        .map(|p| non_negative(p, "unitPrice"))
        .transpose()?;
    let total = item.total.map(|t| non_negative(t, "total")).transpose()?;
    Ok(ValidItem {
        total: line_total(quantity, unit_price, total),
        name,
        quantity,
        unit_price,
    })
}

async fn summary(pool: &SqlitePool, space_id: &str, id: &str) -> AppResult<ListSummary> {
    sqlx::query_as::<_, ListSummary>(concat!(summary_select!(), " AND l.id = ? GROUP BY l.id"))
        .bind(space_id)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(AppError::NotFound("shopping list"))
}

async fn detail(pool: &SqlitePool, space_id: &str, id: &str) -> AppResult<ListDetail> {
    let summary = summary(pool, space_id, id).await?;
    let items = sqlx::query_as::<_, ListItem>(
        "SELECT id, name, quantity, unit_price, total, checked, position \
         FROM shopping_list_items WHERE space_id = ? AND list_id = ? \
         ORDER BY position, id",
    )
    .bind(space_id)
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(ListDetail { summary, items })
}

async fn ensure_list(conn: &mut SqliteConnection, space_id: &str, id: &str) -> AppResult<()> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM shopping_lists WHERE space_id = ? AND id = ?")
            .bind(space_id)
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    found.map(|_| ()).ok_or(AppError::NotFound("shopping list"))
}

async fn insert_items(
    conn: &mut SqliteConnection,
    space_id: &str,
    list_id: &str,
    items: Vec<ItemInput>,
) -> AppResult<()> {
    if items.len() > MAX_ITEMS_PER_REQUEST {
        return Err(AppError::validation(format!(
            "add at most {MAX_ITEMS_PER_REQUEST} items at a time"
        )));
    }
    let items = items
        .into_iter()
        .map(validate_item)
        .collect::<AppResult<Vec<_>>>()?;
    let next: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM shopping_list_items \
         WHERE space_id = ? AND list_id = ?",
    )
    .bind(space_id)
    .bind(list_id)
    .fetch_one(&mut *conn)
    .await?;
    for (offset, item) in items.into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO shopping_list_items \
             (space_id, id, list_id, name, quantity, unit_price, total, checked, position) \
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?)",
        )
        .bind(space_id)
        .bind(Uuid::new_v4().to_string())
        .bind(list_id)
        .bind(&item.name)
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(item.total)
        .bind(next + offset as i64)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn list(State(state): State<AppState>, space: Space) -> AppResult<Json<Vec<ListSummary>>> {
    // Open lists first, then newest; the same order the Flutter screen uses by date.
    let rows = sqlx::query_as::<_, ListSummary>(concat!(
        summary_select!(),
        " GROUP BY l.id ORDER BY l.completed ASC, l.date DESC, l.id"
    ))
    .bind(&space.id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn show(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
) -> AppResult<Json<ListDetail>> {
    Ok(Json(detail(&state.pool, &space.id, &id).await?))
}

async fn create(
    State(state): State<AppState>,
    space: Space,
    Json(body): Json<NewList>,
) -> AppResult<(StatusCode, Json<ListDetail>)> {
    let name = clean_name(&body.name, "name")?;
    let id = Uuid::new_v4().to_string();
    let mut tx = db::write(&state.pool).await?;
    sqlx::query(
        "INSERT INTO shopping_lists (space_id, id, name, date, completed) VALUES (?, ?, ?, ?, 0)",
    )
    .bind(&space.id)
    .bind(&id)
    .bind(&name)
    .bind(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true))
    .execute(&mut *tx)
    .await?;
    insert_items(&mut tx, &space.id, &id, body.items).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(detail(&state.pool, &space.id, &id).await?),
    ))
}

async fn update(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
    Json(body): Json<ListPatch>,
) -> AppResult<Json<ListDetail>> {
    let name = body.name.map(|n| clean_name(&n, "name")).transpose()?;
    // Only what was sent, so someone else's change to the rest is kept.
    let result = sqlx::query(
        "UPDATE shopping_lists SET name = COALESCE(?, name), completed = COALESCE(?, completed) \
         WHERE space_id = ? AND id = ?",
    )
    .bind(name)
    .bind(body.completed)
    .bind(&space.id)
    .bind(&id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("shopping list"));
    }
    Ok(Json(detail(&state.pool, &space.id, &id).await?))
}

async fn remove(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    // Items go with it through the composite foreign key's cascade.
    let result = sqlx::query("DELETE FROM shopping_lists WHERE space_id = ? AND id = ?")
        .bind(&space.id)
        .bind(&id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("shopping list"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn add_items(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
    Json(body): Json<NewItems>,
) -> AppResult<(StatusCode, Json<ListDetail>)> {
    if body.items.is_empty() {
        return Err(AppError::validation("send at least one item"));
    }
    let mut tx = db::write(&state.pool).await?;
    ensure_list(&mut tx, &space.id, &id).await?;
    insert_items(&mut tx, &space.id, &id, body.items).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(detail(&state.pool, &space.id, &id).await?),
    ))
}

async fn update_item(
    State(state): State<AppState>,
    space: Space,
    Path((id, item_id)): Path<(String, String)>,
    Json(body): Json<ItemPatch>,
) -> AppResult<Json<ListDetail>> {
    let mut tx = db::write(&state.pool).await?;
    let current = sqlx::query_as::<_, ListItem>(
        "SELECT id, name, quantity, unit_price, total, checked, position \
         FROM shopping_list_items WHERE space_id = ? AND list_id = ? AND id = ?",
    )
    .bind(&space.id)
    .bind(&id)
    .bind(&item_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound("shopping list item"))?;

    let name = match body.name {
        Some(name) => clean_name(&name, "item name")?,
        None => current.name,
    };
    let quantity = quantity(body.quantity.unwrap_or(current.quantity))?;
    let unit_price = match body.unit_price {
        Some(price) => price.map(|p| non_negative(p, "unitPrice")).transpose()?,
        None => current.unit_price,
    };
    let total = match body.total {
        Some(total) => non_negative(total, "total")?,
        None => current.total,
    };
    let total = line_total(quantity, unit_price, Some(total));
    let checked = body.checked.unwrap_or(current.checked);

    sqlx::query(
        "UPDATE shopping_list_items SET name = ?, quantity = ?, unit_price = ?, total = ?, \
         checked = ? WHERE space_id = ? AND list_id = ? AND id = ?",
    )
    .bind(&name)
    .bind(quantity)
    .bind(unit_price)
    .bind(total)
    .bind(checked)
    .bind(&space.id)
    .bind(&id)
    .bind(&item_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(detail(&state.pool, &space.id, &id).await?))
}

async fn remove_item(
    State(state): State<AppState>,
    space: Space,
    Path((id, item_id)): Path<(String, String)>,
) -> AppResult<Json<ListDetail>> {
    let result = sqlx::query(
        "DELETE FROM shopping_list_items WHERE space_id = ? AND list_id = ? AND id = ?",
    )
    .bind(&space.id)
    .bind(&id)
    .bind(&item_id)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("shopping list item"));
    }
    Ok(Json(detail(&state.pool, &space.id, &id).await?))
}

/// Saves the expense, removes the bought items, and completes the list once it is
/// empty, all or nothing.
async fn checkout(
    State(state): State<AppState>,
    space: Space,
    Path(id): Path<String>,
    Json(body): Json<Checkout>,
) -> AppResult<(StatusCode, Json<CheckoutResult>)> {
    if body.item_ids.is_empty() {
        return Err(AppError::validation("tick at least one item to buy"));
    }
    let mut tx = db::write(&state.pool).await?;
    ensure_list(&mut tx, &space.id, &id).await?;

    for item_id in &body.item_ids {
        let result = sqlx::query(
            "DELETE FROM shopping_list_items WHERE space_id = ? AND list_id = ? AND id = ?",
        )
        .bind(&space.id)
        .bind(&id)
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
        if result.rows_affected() == 0 {
            // Rolls back: the list changed since the page loaded.
            return Err(AppError::Conflict(
                "an item is no longer on this list; reload the list and try again".into(),
            ));
        }
    }

    let transaction_id = transactions::insert(&mut tx, &space, body.transaction).await?;

    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM shopping_list_items WHERE space_id = ? AND list_id = ?",
    )
    .bind(&space.id)
    .bind(&id)
    .fetch_one(&mut *tx)
    .await?;
    if remaining == 0 {
        sqlx::query("UPDATE shopping_lists SET completed = 1 WHERE space_id = ? AND id = ?")
            .bind(&space.id)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(CheckoutResult {
            transaction: transactions::fetch(&state.pool, &space.id, &transaction_id).await?,
            list: detail(&state.pool, &space.id, &id).await?,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priced_lines_multiply_and_unpriced_keep_their_total() {
        assert_eq!(line_total(2.0, Some(3_500.0), None), 7_000.0);
        assert_eq!(line_total(2.0, Some(3_500.0), Some(1.0)), 7_000.0);
        assert_eq!(line_total(1.0, None, Some(15_000.0)), 15_000.0);
        assert_eq!(line_total(1.0, None, None), 0.0);
    }
}
