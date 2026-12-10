//! How prices move over time (ADR-0009 phase 3, web only).
//!
//! The last N months are compared with the N months before. A product is compared only
//! with itself at the same shop, so buying somewhere else never reads as inflation.
//! Each side is the median of regular prices paid, so one odd price does not decide it.

use std::collections::{HashMap, HashSet};

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use chrono::{DateTime, Days, Months, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
    receipt_enrich::{NO_MERCHANT, shop_name},
    routes::{
        analytics::{parse, rfc3339},
        items::{effective_unit_price, lines, priced},
        products::Matches,
    },
};

/// Smaller moves are called steady.
const STEADY: f64 = 0.01;
/// A price that tripled, or fell below a third, is more often a misread receipt.
const OUTLIER: f64 = 3.0;
/// Fewer products than this say nothing about a basket.
const MIN_BASKET: usize = 3;
const LISTED: usize = 5;

pub fn router() -> Router<AppState> {
    Router::new().route("/prices/trends", get(trends))
}

#[derive(Debug, Deserialize)]
pub struct TrendsQuery {
    /// Window length: 3 (default) or 6.
    pub months: Option<u32>,
    /// Last day of the recent window, `YYYY-MM-DD`; today (UTC) when absent.
    pub to: Option<String>,
}

/// One regular purchase.
pub(super) struct Sample {
    pub key: String,
    pub name: String,
    pub shop: String,
    pub date: String,
    pub price: f64,
    pub spend: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Change {
    pub name: String,
    pub shop: String,
    pub before: f64,
    pub now: f64,
    /// `0.08` for 8% dearer.
    pub change: f64,
    #[serde(skip)]
    key: String,
    /// Spent on it at this shop in the recent window.
    #[serde(skip)]
    spend: f64,
}

#[derive(Debug, Serialize)]
pub struct Basket {
    /// What the recent basket cost against the same basket at the earlier prices.
    pub change: f64,
    pub products: usize,
    /// Share of recent itemised spending the comparison covers.
    pub coverage: f64,
}

#[derive(Debug, Serialize)]
pub struct Trends {
    pub months: u32,
    /// Null until at least three products can be compared.
    pub basket: Option<Basket>,
    /// Products compared, at one or more shops.
    pub compared: usize,
    pub up: Vec<Change>,
    pub down: Vec<Change>,
    /// Changed too much to be believed; left out of the basket.
    pub outliers: Vec<Change>,
}

/// Start of the earlier window, start of the recent one, and the end of both.
pub(super) struct Windows {
    start: String,
    middle: String,
    end: String,
}

impl Windows {
    pub(super) fn ending(last_day: DateTime<Utc>, months: u32) -> AppResult<Self> {
        let far = || AppError::validation("to is out of range");
        let end = last_day.checked_add_days(Days::new(1)).ok_or_else(far)?;
        let back = |n: u32| end.checked_sub_months(Months::new(n)).ok_or_else(far);
        Ok(Self {
            start: rfc3339(back(months * 2)?),
            middle: rfc3339(back(months)?),
            end: rfc3339(end),
        })
    }

    fn recent(&self, date: &str) -> bool {
        date >= self.middle.as_str() && date < self.end.as_str()
    }

    fn earlier(&self, date: &str) -> bool {
        date >= self.start.as_str() && date < self.middle.as_str()
    }
}

pub(super) fn today() -> DateTime<Utc> {
    Utc::now().date_naive().and_time(NaiveTime::MIN).and_utc()
}

fn median(mut prices: Vec<f64>) -> Option<f64> {
    if prices.is_empty() {
        return None;
    }
    prices.sort_by(f64::total_cmp);
    let mid = prices.len() / 2;
    Some(if prices.len().is_multiple_of(2) {
        (prices[mid - 1] + prices[mid]) / 2.0
    } else {
        prices[mid]
    })
}

/// Every product bought at the same shop in both windows.
pub(super) fn compare(samples: &[Sample], windows: &Windows) -> Vec<Change> {
    let mut groups: HashMap<(&str, &str), Vec<&Sample>> = HashMap::new();
    for sample in samples {
        // Without a shop there is no telling whether it was the same one.
        if sample.price > 0.0 && sample.shop != NO_MERCHANT {
            groups
                .entry((sample.key.as_str(), sample.shop.as_str()))
                .or_default()
                .push(sample);
        }
    }
    let mut out: Vec<Change> = groups
        .into_values()
        .filter_map(|group| {
            let prices = |keep: &dyn Fn(&str) -> bool| {
                median(
                    group
                        .iter()
                        .filter(|s| keep(&s.date))
                        .map(|s| s.price)
                        .collect(),
                )
            };
            let before = prices(&|d| windows.earlier(d))?;
            let now = prices(&|d| windows.recent(d))?;
            Some(Change {
                name: group[0].name.clone(),
                shop: group[0].shop.clone(),
                key: group[0].key.clone(),
                before,
                now,
                change: now / before - 1.0,
                spend: group
                    .iter()
                    .filter(|s| windows.recent(&s.date))
                    .map(|s| s.spend)
                    .sum(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.shop.cmp(&b.shop).then_with(|| a.name.cmp(&b.name)));
    out
}

fn products(changes: &[Change]) -> usize {
    changes
        .iter()
        .map(|c| c.key.as_str())
        .collect::<HashSet<_>>()
        .len()
}

fn summarize(changes: Vec<Change>, recent_spend: f64, months: u32) -> Trends {
    let (outliers, changes): (Vec<Change>, Vec<Change>) = changes.into_iter().partition(|c| {
        let ratio = c.change + 1.0;
        !(1.0 / OUTLIER..=OUTLIER).contains(&ratio)
    });
    let compared = products(&changes);
    let spent: f64 = changes.iter().map(|c| c.spend).sum();
    let earlier: f64 = changes.iter().map(|c| c.spend * c.before / c.now).sum();
    let basket = (compared >= MIN_BASKET && earlier > 0.0).then(|| Basket {
        change: spent / earlier - 1.0,
        products: compared,
        coverage: (spent / recent_spend).min(1.0),
    });

    let mut up: Vec<Change> = changes
        .iter()
        .filter(|c| c.change >= STEADY)
        .cloned()
        .collect();
    up.sort_by(|a, b| b.change.total_cmp(&a.change));
    up.truncate(LISTED);
    let mut down: Vec<Change> = changes
        .into_iter()
        .filter(|c| c.change <= -STEADY)
        .collect();
    down.sort_by(|a, b| a.change.total_cmp(&b.change));
    down.truncate(LISTED);
    Trends {
        months,
        basket,
        compared,
        up,
        down,
        outliers,
    }
}

async fn trends(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<TrendsQuery>,
) -> AppResult<Json<Trends>> {
    let months = match params.months.unwrap_or(3) {
        months @ (3 | 6) => months,
        _ => return Err(AppError::validation("months must be 3 or 6")),
    };
    let last_day = match params.to.as_deref() {
        Some(to) => parse(to, "to")?,
        None => today(),
    };
    let windows = Windows::ending(last_day, months)?;
    let matches = Matches::load(&state.pool, &user.id).await?;
    let range = (windows.start.clone(), windows.end.clone());
    let rows: Vec<_> = priced(lines(&state, &user.id, Some(range)).await?).collect();
    let recent_spend = rows
        .iter()
        .filter(|r| windows.recent(&r.date))
        .map(|r| r.total)
        .sum();
    let samples: Vec<Sample> = rows
        .iter()
        .filter_map(|row| {
            let product = matches.resolve(&row.name);
            (!product.promo && !row.discounted).then(|| Sample {
                key: product.key,
                name: product.display,
                shop: shop_name(&row.merchant),
                date: row.date.clone(),
                price: effective_unit_price(row),
                spend: row.total,
            })
        })
        .collect();
    Ok(Json(summarize(
        compare(&samples, &windows),
        recent_spend,
        months,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows() -> Windows {
        Windows::ending(parse("2026-12-10", "to").unwrap(), 3).unwrap()
    }

    fn sample(name: &str, shop: &str, day: &str, price: f64, quantity: f64) -> Sample {
        Sample {
            key: name.into(),
            name: name.into(),
            shop: shop.into(),
            date: format!("{day}T05:00:00.000Z"),
            price,
            spend: price * quantity,
        }
    }

    #[test]
    fn windows_are_equal_neighbours_that_include_the_last_day() {
        let w = windows();
        assert!(w.recent("2026-12-10T23:59:59.999Z"));
        assert!(!w.recent("2026-12-11T00:00:00.000Z"));
        assert!(w.recent("2026-09-11T00:00:00.000Z"));
        assert!(w.earlier("2026-09-10T23:59:59.999Z"));
        assert!(!w.earlier("2026-06-10T23:59:59.999Z"));
    }

    #[test]
    fn medians_ignore_one_odd_price() {
        assert_eq!(median(vec![3500.0, 35000.0, 3600.0]), Some(3600.0));
        assert_eq!(median(vec![3500.0, 3700.0]), Some(3600.0));
        assert_eq!(median(vec![]), None);
    }

    #[test]
    fn switching_shops_is_not_inflation() {
        let changes = compare(
            &[
                sample("Water", "Indomaret", "2026-07-01", 3000.0, 1.0),
                sample("Water", "Alfamart", "2026-12-01", 4000.0, 1.0),
                sample("Rice", NO_MERCHANT, "2026-07-01", 60000.0, 1.0),
                sample("Rice", NO_MERCHANT, "2026-12-01", 70000.0, 1.0),
            ],
            &windows(),
        );
        assert!(changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn the_basket_weighs_products_by_what_was_spent() {
        let mut samples = Vec::new();
        for (name, before, now, quantity) in [
            ("Rice", 100.0, 110.0, 10.0),
            ("Salt", 100.0, 200.0, 1.0),
            ("Tea", 100.0, 90.0, 1.0),
            ("Misread", 100.0, 1000.0, 1.0),
        ] {
            samples.push(sample(name, "Indomaret", "2026-07-01", before, 1.0));
            samples.push(sample(name, "Indomaret", "2026-12-01", now, quantity));
        }
        let trends = summarize(compare(&samples, &windows()), 2780.0, 3);
        let basket = trends.basket.unwrap();
        // 1,390 now for what would have cost 1,200: not the plain average of +33%.
        assert!((basket.change - 190.0 / 1200.0).abs() < 1e-9);
        assert_eq!(basket.products, 3);
        assert!((basket.coverage - 0.5).abs() < 1e-9);
        assert_eq!(trends.outliers[0].name, "Misread");
        let names = |c: &[Change]| c.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&trends.up), ["Salt", "Rice"]);
        assert_eq!(names(&trends.down), ["Tea"]);
    }

    #[test]
    fn two_products_are_not_a_basket() {
        let samples: Vec<Sample> = ["Rice", "Tea"]
            .iter()
            .flat_map(|n| {
                [
                    sample(n, "Indomaret", "2026-07-01", 100.0, 1.0),
                    sample(n, "Indomaret", "2026-12-01", 110.0, 1.0),
                ]
            })
            .collect();
        let trends = summarize(compare(&samples, &windows()), 220.0, 3);
        assert!(trends.basket.is_none());
        assert_eq!(trends.compared, 2);
    }
}
