//! What was bought: top items per category, and each item's price over time.
//!
//! Ported from the Flutter `ItemAnalyticsCalculator` and `PriceHistoryCalculator`,
//! with web-only additions (ADR-0009): purchases are grouped by product identity
//! (`item_names::identify`: brand, words, and size, so `KNZLER SNGLES KJU 65` and
//! `Kanzler Singles Keju 65 g` are one product), prices are also compared per 100 ml
//! or 100 g, promotion lines are flagged, and shops compare by chain. Only spending
//! (never income) counts. The account's confirmed matches (`products`) apply on top.

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

use crate::{
    AppState,
    auth::Space,
    error::{AppError, AppResult},
    item_names::identify,
    receipt_enrich::shop_name,
    routes::{
        analytics::{SpendingQuery, normalize_range, rfc3339},
        price_trends::{self, Change, Sample, Windows},
        products::Matches,
    },
};

/// Items shown per category, as in the Flutter app.
const TOP_ITEM_LIMIT: usize = 5;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/analytics/top-items", get(top_items))
        .route("/prices", get(price_list))
        .route("/prices/history", get(price_history))
}

#[derive(FromRow)]
pub(super) struct LineRow {
    pub(super) transaction_id: String,
    pub(super) date: String,
    pub(super) merchant: String,
    pub(super) category: String,
    pub(super) category_name: String,
    pub(super) name: String,
    pub(super) quantity: f64,
    pub(super) unit_price: Option<f64>,
    pub(super) weight: Option<f64>,
    /// What the line cost after its own discount.
    pub(super) total: f64,
    /// It had a discount, so it is not a regular price.
    pub(super) discounted: bool,
}

/// A discounted line has no unit price here, so its price is what was paid per unit.
/// Spending line items, newest first, optionally limited to a date range.
pub(super) async fn lines(
    state: &AppState,
    space_id: &str,
    range: Option<(String, String)>,
) -> AppResult<Vec<LineRow>> {
    let (from, to) = range.unwrap_or_else(|| (String::new(), "9999".into()));
    Ok(sqlx::query_as::<_, LineRow>(
        "SELECT t.id AS transaction_id, t.date, t.merchant, t.category, \
         COALESCE(c.name, t.category) AS category_name, \
         i.name, i.quantity, \
         CASE WHEN i.discount > 0 THEN NULL ELSE i.unit_price END AS unit_price, \
         i.weight, i.total - i.discount AS total, i.discount > 0 AS discounted \
         FROM transaction_items i \
         JOIN transactions t ON t.space_id = i.space_id AND t.id = i.transaction_id \
         LEFT JOIN categories c ON c.space_id = t.space_id AND c.id = t.category \
         WHERE i.space_id = ? AND t.type = 'expense' AND t.date >= ? AND t.date <= ? \
         ORDER BY t.date DESC, i.position",
    )
    .bind(space_id)
    .bind(from)
    .bind(to)
    .fetch_all(&state.pool)
    .await?)
}

/// The printed name of every purchase, one entry per line bought.
pub(crate) async fn purchased_names(pool: &SqlitePool, space_id: &str) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT i.name FROM transaction_items i \
         JOIN transactions t ON t.space_id = i.space_id AND t.id = i.transaction_id \
         WHERE i.space_id = ? AND t.type = 'expense' AND i.total > i.discount",
    )
    .bind(space_id)
    .fetch_all(pool)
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
    space: Space,
    Query(params): Query<SpendingQuery>,
) -> AppResult<Json<Vec<CategoryTopItems>>> {
    let (from, to) = normalize_range(&params)?;
    let rows = lines(&state, &space.id, Some((rfc3339(from), rfc3339(to)))).await?;
    let matches = Matches::load(&state.pool, &space.id).await?;
    Ok(Json(rank_top_items(rows, &matches)))
}

fn rank_top_items(rows: Vec<LineRow>, matches: &Matches) -> Vec<CategoryTopItems> {
    // category -> (name, item key -> TopItem)
    let mut by_category: HashMap<String, (String, HashMap<String, TopItem>)> = HashMap::new();
    for row in rows {
        let (_, items) = by_category
            .entry(row.category.clone())
            .or_insert_with(|| (row.category_name.clone(), HashMap::new()));
        let identity = matches.resolve(&row.name);
        let item = items.entry(identity.key).or_insert_with(|| TopItem {
            name: identity.display,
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
    pub size: Option<String>,
    pub purchase_count: usize,
    pub last_date: String,
    pub last_merchant: String,
    pub latest_unit_price: f64,
    /// Latest price per 100 ml or 100 g, when the size is known.
    pub latest_per_hundred: Option<f64>,
    /// `100 ml` or `100 g`.
    pub per_basis: Option<&'static str>,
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
    /// The shop as saved on the transaction.
    pub merchant: String,
    /// The shop prices are compared by (the chain when there is one).
    pub shop: String,
    /// The name as the receipt printed it.
    pub printed_as: String,
    /// A promotion or discount line, left out of the regular price stats.
    pub promo: bool,
    pub per_hundred: Option<f64>,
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
    pub size: Option<String>,
    pub per_basis: Option<&'static str>,
    /// Every way a receipt printed this product.
    pub printed_as: Vec<String>,
    /// Names this account folded into the product; each can be undone.
    pub merged: Vec<String>,
    /// Oldest first, for charting.
    pub points: Vec<PricePoint>,
    pub latest_per_hundred: Option<f64>,
    /// Stats use regular prices; promotions only when there is nothing else.
    pub latest: f64,
    pub average: f64,
    pub min: f64,
    pub max: f64,
    /// Cheapest latest price first: where it is cheapest to buy now.
    pub merchants: Vec<MerchantPrice>,
    /// Change per shop over the last 3 months, and over the last 6, each against the
    /// same length of time before.
    pub three_months: Vec<Change>,
    pub six_months: Vec<Change>,
}

pub(super) fn effective_unit_price(row: &LineRow) -> f64 {
    match row.unit_price {
        Some(price) => price,
        None if row.quantity > 0.0 => row.total / row.quantity,
        None => row.total,
    }
}

/// Lines that are real purchases: voided lines carry zero or negative totals.
pub(super) fn priced(rows: Vec<LineRow>) -> impl Iterator<Item = LineRow> {
    rows.into_iter().filter(|r| r.total > 0.0)
}

async fn price_list(
    State(state): State<AppState>,
    space: Space,
    Query(params): Query<PriceListQuery>,
) -> AppResult<Json<Vec<PriceSummary>>> {
    let search = params
        .search
        .as_deref()
        .map(|s| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        })
        .unwrap_or_default();
    let matches = Matches::load(&state.pool, &space.id).await?;
    let rows = lines(&state, &space.id, None).await?;
    // Rows are newest first, so the first row per product is its latest purchase.
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, PriceSummary> = HashMap::new();
    // A product matches when any of its printings or its readable name does, so a
    // search for `knzler` still counts the purchases printed `KANZLER`.
    let mut matched: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Products whose newest purchase so far was a promotion.
    let mut promo_only: std::collections::HashSet<String> = std::collections::HashSet::new();
    for row in priced(rows) {
        let mut identity = matches.resolve(&row.name);
        identity.promo |= row.discounted;
        if search.is_empty()
            || identify(&row.name).display.to_lowercase().contains(&search)
            || identity.display.to_lowercase().contains(&search)
            || row.name.to_lowercase().contains(&search)
        {
            matched.insert(identity.key.clone());
        }
        let price = effective_unit_price(&row);
        match by_key.get_mut(&identity.key) {
            Some(summary) => {
                summary.purchase_count += 1;
                // The latest price shown is the latest regular one, as on the item page.
                if !identity.promo && promo_only.remove(&identity.key) {
                    let per = identity.per_hundred(price);
                    summary.latest_unit_price = price;
                    summary.latest_per_hundred = per.map(|(p, _)| p);
                }
            }
            None => {
                if identity.promo {
                    promo_only.insert(identity.key.clone());
                }
                let per = identity.per_hundred(price);
                order.push(identity.key.clone());
                by_key.insert(
                    identity.key.clone(),
                    PriceSummary {
                        size: identity.size.as_ref().map(|s| s.label()),
                        name: identity.display,
                        purchase_count: 1,
                        last_merchant: shop_name(&row.merchant),
                        latest_unit_price: price,
                        latest_per_hundred: per.map(|(p, _)| p),
                        per_basis: per.map(|(_, b)| b),
                        last_date: row.date,
                    },
                );
            }
        }
    }
    order.retain(|k| matched.contains(k));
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
    space: Space,
    Query(params): Query<PriceHistoryQuery>,
) -> AppResult<Json<PriceHistory>> {
    if params.name.trim().is_empty() {
        return Err(AppError::validation("name must not be empty"));
    }
    let matches = Matches::load(&state.pool, &space.id).await?;
    let key = matches.resolve(&params.name).key;
    let rows: Vec<LineRow> = priced(lines(&state, &space.id, None).await?)
        .filter(|r| matches.resolve(&r.name).key == key)
        .collect();
    build_history(rows, &matches)
        .map(Json)
        .ok_or(AppError::NotFound("item"))
}

fn build_history(mut rows: Vec<LineRow>, matches: &Matches) -> Option<PriceHistory> {
    // Every row is the same product, so any of them names it; prefer one whose size is known.
    let identity = rows
        .iter()
        .map(|r| matches.resolve(&r.name))
        .max_by_key(|i| i.size.is_some())?;
    rows.reverse(); // oldest first
    let mut printed_as: Vec<String> = Vec::new();
    let points: Vec<PricePoint> = rows
        .iter()
        .map(|r| {
            let printed = r.name.trim().to_string();
            if !printed_as.iter().any(|p| p.eq_ignore_ascii_case(&printed)) {
                printed_as.push(printed.clone());
            }
            let price = effective_unit_price(r);
            PricePoint {
                transaction_id: r.transaction_id.clone(),
                date: r.date.clone(),
                shop: shop_name(&r.merchant),
                merchant: r.merchant.clone(),
                promo: r.discounted || identify(&r.name).promo,
                per_hundred: identity.per_hundred(price).map(|(p, _)| p),
                printed_as: printed,
                quantity: r.quantity,
                unit_price: r.unit_price,
                weight: r.weight,
                total: r.total,
                effective_unit_price: price,
            }
        })
        .collect();

    // A promotion is a real price paid, but not the regular one.
    let regular: Vec<&PricePoint> = points.iter().filter(|p| !p.promo).collect();
    let basis: Vec<&PricePoint> = if regular.is_empty() {
        points.iter().collect()
    } else {
        regular
    };
    let prices: Vec<f64> = basis.iter().map(|p| p.effective_unit_price).collect();
    let average = prices.iter().sum::<f64>() / prices.len() as f64;
    let latest = *prices.last()?;

    let mut merchants: Vec<MerchantPrice> = Vec::new();
    for point in &basis {
        match merchants.iter_mut().find(|m| m.merchant == point.shop) {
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
                merchant: point.shop.clone(),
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

    let samples: Vec<Sample> = points
        .iter()
        .filter(|p| !p.promo)
        .map(|p| Sample {
            key: identity.key.clone(),
            name: identity.display.clone(),
            shop: p.shop.clone(),
            date: p.date.clone(),
            price: p.effective_unit_price,
            spend: p.total,
        })
        .collect();
    let changes = |months| {
        let windows = Windows::ending(price_trends::today(), months).ok()?;
        Some(price_trends::compare(&samples, &windows))
    };

    let per = identity.per_hundred(latest);
    Some(PriceHistory {
        name: identity.display.clone(),
        size: identity.size.as_ref().map(|s| s.label()),
        per_basis: per.map(|(_, b)| b),
        latest_per_hundred: per.map(|(p, _)| p),
        printed_as,
        merged: matches.merged_into(&identity.key),
        latest,
        average,
        min: prices.iter().copied().fold(f64::INFINITY, f64::min),
        max: prices.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        three_months: changes(3)?,
        six_months: changes(6)?,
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
            discounted: false,
        }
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
        let ranked = rank_top_items(rows, &Matches::default());
        assert_eq!(ranked[0].category, "Transport");
        let food = &ranked[1];
        assert_eq!(food.items_total, 25700.0);
        assert_eq!(food.items[0].name, "Roti Tawar");
        // Two spellings of one item, under its readable name.
        assert_eq!(food.items[1].name, "Le Minerale 600 ml");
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
        let history = build_history(rows, &Matches::default()).unwrap();
        assert_eq!(history.name, "Le Minerale 600 ml");
        assert_eq!(history.size.as_deref(), Some("600 ml"));
        // Printings that differ only in case are listed once.
        assert_eq!(history.printed_as, ["Le Minerale 600ml"]);
        assert_eq!(history.latest_per_hundred.map(|p| p.round()), Some(583.0));
        assert_eq!(history.per_basis, Some("100 ml"));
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

    #[test]
    fn promotions_stay_in_the_history_but_out_of_the_regular_price() {
        let rows = vec![
            row(
                "2026-12-09",
                "Indomaret",
                "Food",
                "LE MINERALE 600ML PROMO",
                1.0,
                Some(2500.0),
                2500.0,
            ),
            row(
                "2026-12-01",
                "BARAT-JAKARTA UTARA Indimaret",
                "Food",
                "LE MINERALE 600ML",
                1.0,
                Some(3500.0),
                3500.0,
            ),
        ];
        let history = build_history(rows, &Matches::default()).unwrap();
        assert_eq!(history.points.len(), 2);
        assert!(history.points[1].promo);
        assert_eq!(
            history.latest, 3500.0,
            "the promo price is not the regular one"
        );
        assert_eq!(history.min, 3500.0);
        // A misspelled shop name still compares as the chain.
        assert_eq!(history.points[0].shop, "Indomaret");
        assert_eq!(history.merchants.len(), 1);
    }
}
