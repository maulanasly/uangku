//! What was bought: top items per category, and each item's price over time.
//!
//! Ported from the Flutter `ItemAnalyticsCalculator` and `PriceHistoryCalculator`:
//! line items are grouped by name, case- and space-insensitively, and only spending
//! (never income) counts. The web adds a per-merchant price comparison.

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
    routes::analytics::{SpendingQuery, normalize_range, rfc3339},
};

/// Items shown per category, as in the Flutter app.
const TOP_ITEM_LIMIT: usize = 5;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/analytics/top-items", get(top_items))
        .route("/prices", get(price_list))
        .route("/prices/history", get(price_history))
}

/// The grouping key: case-insensitive, with runs of spaces collapsed.
pub fn item_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(FromRow)]
struct LineRow {
    transaction_id: String,
    date: String,
    merchant: String,
    category: String,
    category_name: String,
    name: String,
    quantity: f64,
    unit_price: Option<f64>,
    weight: Option<f64>,
    total: f64,
}

/// Spending line items, newest first, optionally limited to a date range.
async fn lines(
    state: &AppState,
    user_id: &str,
    range: Option<(String, String)>,
) -> AppResult<Vec<LineRow>> {
    let (from, to) = range.unwrap_or_else(|| (String::new(), "9999".into()));
    Ok(sqlx::query_as::<_, LineRow>(
        "SELECT t.id AS transaction_id, t.date, t.merchant, t.category, \
         COALESCE(c.name, t.category) AS category_name, \
         i.name, i.quantity, i.unit_price, i.weight, i.total \
         FROM transaction_items i \
         JOIN transactions t ON t.user_id = i.user_id AND t.id = i.transaction_id \
         LEFT JOIN categories c ON c.user_id = t.user_id AND c.id = t.category \
         WHERE i.user_id = ? AND t.type = 'expense' AND t.date >= ? AND t.date <= ? \
         ORDER BY t.date DESC, i.position",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(&state.pool)
    .await?)
}

// ---------------------------------------------------------------- top items

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopItem {
    pub name: String,
    pub total: f64,
    pub purchase_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryTopItems {
    pub category: String,
    pub name: String,
    /// All itemised spending in the category, so categories rank by what was bought.
    pub items_total: f64,
    pub items: Vec<TopItem>,
}

async fn top_items(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<SpendingQuery>,
) -> AppResult<Json<Vec<CategoryTopItems>>> {
    let (from, to) = normalize_range(&params)?;
    let rows = lines(&state, &user.id, Some((rfc3339(from), rfc3339(to)))).await?;
    Ok(Json(rank_top_items(rows)))
}

fn rank_top_items(rows: Vec<LineRow>) -> Vec<CategoryTopItems> {
    // category -> (name, item key -> TopItem)
    let mut by_category: HashMap<String, (String, HashMap<String, TopItem>)> = HashMap::new();
    for row in rows {
        let (_, items) = by_category
            .entry(row.category.clone())
            .or_insert_with(|| (row.category_name.clone(), HashMap::new()));
        // Rows are newest first, so the display name is the most recent spelling.
        let item = items.entry(item_key(&row.name)).or_insert_with(|| TopItem {
            name: row.name.trim().to_string(),
            total: 0.0,
            purchase_count: 0,
        });
        item.total += row.total;
        item.purchase_count += 1;
    }

    let mut out: Vec<CategoryTopItems> = by_category
        .into_iter()
        .map(|(category, (name, items))| {
            let items_total = items.values().map(|i| i.total).sum();
            let mut items: Vec<TopItem> = items.into_values().filter(|i| i.total > 0.0).collect();
            items.sort_by(|a, b| {
                b.total
                    .total_cmp(&a.total)
                    .then_with(|| a.name.cmp(&b.name))
            });
            items.truncate(TOP_ITEM_LIMIT);
            CategoryTopItems {
                category,
                name,
                items_total,
                items,
            }
        })
        .filter(|c| !c.items.is_empty())
        .collect();
    out.sort_by(|a, b| {
        b.items_total
            .total_cmp(&a.items_total)
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

// ---------------------------------------------------------------- prices

#[derive(Debug, Deserialize)]
pub struct PriceListQuery {
    pub search: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceSummary {
    pub name: String,
    pub purchase_count: usize,
    pub last_date: String,
    pub last_merchant: String,
    pub latest_unit_price: f64,
}

#[derive(Debug, Deserialize)]
pub struct PriceHistoryQuery {
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PricePoint {
    pub transaction_id: String,
    pub date: String,
    pub merchant: String,
    pub quantity: f64,
    pub unit_price: Option<f64>,
    pub weight: Option<f64>,
    pub total: f64,
    /// The recorded unit price, or total / quantity when only a total was recorded.
    pub effective_unit_price: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MerchantPrice {
    pub merchant: String,
    pub purchase_count: usize,
    pub latest_unit_price: f64,
    pub average_unit_price: f64,
    pub last_date: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceHistory {
    pub name: String,
    /// Oldest first, for charting.
    pub points: Vec<PricePoint>,
    pub latest: f64,
    pub average: f64,
    pub min: f64,
    pub max: f64,
    /// Cheapest latest price first: where it is cheapest to buy now.
    pub merchants: Vec<MerchantPrice>,
}

fn effective_unit_price(row: &LineRow) -> f64 {
    match row.unit_price {
        Some(price) => price,
        None if row.quantity > 0.0 => row.total / row.quantity,
        None => row.total,
    }
}

/// Lines that are real purchases: voided lines carry zero or negative totals.
fn priced(rows: Vec<LineRow>) -> impl Iterator<Item = LineRow> {
    rows.into_iter().filter(|r| r.total > 0.0)
}

async fn price_list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<PriceListQuery>,
) -> AppResult<Json<Vec<PriceSummary>>> {
    let search = params.search.as_deref().map(item_key).unwrap_or_default();
    let rows = lines(&state, &user.id, None).await?;
    // Rows are newest first, so the first row per item is its latest purchase.
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, PriceSummary> = HashMap::new();
    for row in priced(rows) {
        let key = item_key(&row.name);
        if !search.is_empty() && !key.contains(&search) {
            continue;
        }
        match by_key.get_mut(&key) {
            Some(summary) => summary.purchase_count += 1,
            None => {
                order.push(key.clone());
                by_key.insert(
                    key,
                    PriceSummary {
                        name: row.name.trim().to_string(),
                        purchase_count: 1,
                        last_merchant: row.merchant.clone(),
                        latest_unit_price: effective_unit_price(&row),
                        last_date: row.date,
                    },
                );
            }
        }
    }
    // Most recently bought first: the list is for checking what things cost now.
    Ok(Json(
        order
            .into_iter()
            .filter_map(|k| by_key.remove(&k))
            .collect(),
    ))
}

async fn price_history(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<PriceHistoryQuery>,
) -> AppResult<Json<PriceHistory>> {
    let key = item_key(&params.name);
    if key.is_empty() {
        return Err(AppError::validation("name must not be empty"));
    }
    let rows: Vec<LineRow> = priced(lines(&state, &user.id, None).await?)
        .filter(|r| item_key(&r.name) == key)
        .collect();
    build_history(rows)
        .map(Json)
        .ok_or(AppError::NotFound("item"))
}

fn build_history(mut rows: Vec<LineRow>) -> Option<PriceHistory> {
    let name = rows.first()?.name.trim().to_string();
    rows.reverse(); // oldest first
    let points: Vec<PricePoint> = rows
        .iter()
        .map(|r| PricePoint {
            transaction_id: r.transaction_id.clone(),
            date: r.date.clone(),
            merchant: r.merchant.clone(),
            quantity: r.quantity,
            unit_price: r.unit_price,
            weight: r.weight,
            total: r.total,
            effective_unit_price: effective_unit_price(r),
        })
        .collect();
    let prices: Vec<f64> = points.iter().map(|p| p.effective_unit_price).collect();
    let average = prices.iter().sum::<f64>() / prices.len() as f64;

    let mut merchants: Vec<MerchantPrice> = Vec::new();
    for point in &points {
        let label = if point.merchant.trim().is_empty() {
            "No merchant".to_string()
        } else {
            point.merchant.trim().to_string()
        };
        match merchants
            .iter_mut()
            .find(|m| m.merchant.eq_ignore_ascii_case(&label))
        {
            Some(m) => {
                m.average_unit_price = (m.average_unit_price * m.purchase_count as f64
                    + point.effective_unit_price)
                    / (m.purchase_count + 1) as f64;
                m.purchase_count += 1;
                // Points are oldest first, so the last one seen is the latest.
                m.latest_unit_price = point.effective_unit_price;
                m.last_date = point.date.clone();
            }
            None => merchants.push(MerchantPrice {
                merchant: label,
                purchase_count: 1,
                latest_unit_price: point.effective_unit_price,
                average_unit_price: point.effective_unit_price,
                last_date: point.date.clone(),
            }),
        }
    }
    merchants.sort_by(|a, b| {
        a.latest_unit_price
            .total_cmp(&b.latest_unit_price)
            .then_with(|| a.merchant.cmp(&b.merchant))
    });

    Some(PriceHistory {
        name,
        latest: *prices.last()?,
        average,
        min: prices.iter().copied().fold(f64::INFINITY, f64::min),
        max: prices.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        points,
        merchants,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        date: &str,
        merchant: &str,
        category: &str,
        name: &str,
        qty: f64,
        unit: Option<f64>,
        total: f64,
    ) -> LineRow {
        LineRow {
            transaction_id: format!("t-{date}"),
            date: date.into(),
            merchant: merchant.into(),
            category: category.into(),
            category_name: category.into(),
            name: name.into(),
            quantity: qty,
            unit_price: unit,
            weight: None,
            total,
        }
    }

    #[test]
    fn keys_ignore_case_and_spacing() {
        assert_eq!(item_key("  LE  MINERALE 600ML "), "le minerale 600ml");
        assert_eq!(item_key("Le Minerale 600ml"), "le minerale 600ml");
    }

    #[test]
    fn ranks_items_within_categories_and_categories_by_item_spend() {
        let rows = vec![
            row(
                "2026-12-09",
                "Indomaret",
                "Food",
                "Le Minerale 600ml",
                2.0,
                Some(3500.0),
                7000.0,
            ),
            row(
                "2026-12-05",
                "Alfamart",
                "Food",
                "LE MINERALE 600ML",
                1.0,
                Some(3700.0),
                3700.0,
            ),
            row(
                "2026-12-05",
                "Alfamart",
                "Food",
                "Roti tawar",
                1.0,
                None,
                15000.0,
            ),
            row(
                "2026-12-04",
                "Shell",
                "Transport",
                "Pertamax",
                10.0,
                Some(13000.0),
                130000.0,
            ),
        ];
        let ranked = rank_top_items(rows);
        assert_eq!(ranked[0].category, "Transport");
        let food = &ranked[1];
        assert_eq!(food.items_total, 25700.0);
        assert_eq!(food.items[0].name, "Roti tawar");
        // Two spellings of one item, named by the most recent purchase.
        assert_eq!(food.items[1].name, "Le Minerale 600ml");
        assert_eq!(food.items[1].purchase_count, 2);
        assert_eq!(food.items[1].total, 10700.0);
    }

    #[test]
    fn history_compares_merchants_and_derives_missing_unit_prices() {
        // Newest first, as the query returns them.
        let rows = vec![
            row(
                "2026-12-09",
                "Indomaret",
                "Food",
                "Le Minerale 600ml",
                2.0,
                Some(3500.0),
                7000.0,
            ),
            row(
                "2026-12-05",
                "Alfamart",
                "Food",
                "LE MINERALE 600ML",
                1.0,
                Some(3700.0),
                3700.0,
            ),
            row(
                "2026-11-20",
                "Indomaret",
                "Food",
                "Le Minerale 600ml",
                3.0,
                None,
                9900.0,
            ),
        ];
        let history = build_history(rows).unwrap();
        assert_eq!(history.name, "Le Minerale 600ml");
        let prices: Vec<f64> = history
            .points
            .iter()
            .map(|p| p.effective_unit_price)
            .collect();
        assert_eq!(
            prices,
            [3300.0, 3700.0, 3500.0],
            "oldest first; 9,900 / 3 = 3,300"
        );
        assert_eq!(history.latest, 3500.0);
        assert_eq!(history.min, 3300.0);
        assert_eq!(history.max, 3700.0);
        assert_eq!(history.merchants[0].merchant, "Indomaret");
        assert_eq!(history.merchants[0].latest_unit_price, 3500.0);
        assert_eq!(history.merchants[0].average_unit_price, 3400.0);
        assert_eq!(history.merchants[0].purchase_count, 2);
        assert_eq!(history.merchants[1].merchant, "Alfamart");
    }
}
