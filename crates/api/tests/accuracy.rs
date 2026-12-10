//! Records that must not mislead: discounts, duplicates, and totals past one page.

mod common;

use axum::http::{Method, StatusCode};
use common::{Authed, call, sibling, test_app};
use serde_json::{Value, json};

async fn get(client: &Authed, uri: &str) -> Value {
    let (status, body) = call(client, Method::GET, uri, None).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body:?}");
    body
}

async fn save(client: &Authed, body: Value) -> (StatusCode, Value) {
    call(client, Method::POST, "/api/transactions", Some(body)).await
}

#[tokio::test]
async fn a_discount_lowers_what_an_item_cost() {
    let client = test_app().await;
    // The owner's Yogya receipt: Rp665.000 printed, Rp332.500 paid.
    let items: Vec<Value> = [230000.0, 95000.0, 110000.0, 230000.0]
        .iter()
        .map(|total| json!({ "name": "P CRDN UWL", "total": total, "discount": total / 2.0 }))
        .collect();
    let (status, saved) = save(
        &client,
        json!({ "date": "2026-12-01T05:00:00Z", "amount": 332500, "category": "cat_food",
                "merchant": "Yogya Junction", "items": items }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{saved:?}");
    assert_eq!(saved["items"][0]["total"], 230000.0);
    assert_eq!(saved["items"][0]["discount"], 115000.0);

    let top = get(
        &client,
        "/api/analytics/top-items?from=2026-12-01&to=2026-12-31",
    )
    .await;
    assert_eq!(top[0]["itemsTotal"], 332500.0);

    // Paid price, marked as a promotion; a later full price is the regular one.
    save(
        &client,
        json!({ "date": "2026-12-05T05:00:00Z", "amount": 200000, "category": "cat_food",
                "merchant": "Yogya Junction",
                "items": [{ "name": "P CRDN UWL", "unitPrice": 200000, "total": 200000 }] }),
    )
    .await;
    let history = get(&client, "/api/prices/history?name=P%20CRDN%20UWL").await;
    assert_eq!(history["points"][0]["effectiveUnitPrice"], 115000.0);
    assert_eq!(history["points"][0]["promo"], true);
    assert_eq!(history["min"], 200000.0);

    let (status, _) = save(
        &client,
        json!({ "date": "2026-12-05T05:00:00Z", "amount": 1, "category": "cat_food",
                "items": [{ "name": "X", "total": 10, "discount": 11 }] }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_second_copy_is_found_even_when_the_shop_reads_differently() {
    let client = test_app().await;
    save(
        &client,
        json!({ "date": "2022-01-21T05:00:00Z", "amount": 75400, "category": "cat_food",
                "merchant": "VC NUTRIJEL KONNYAKU/FORISA NU :" }),
    )
    .await;
    let uri =
        |date: &str, amount: &str| format!("/api/transactions/similar?date={date}&amount={amount}");
    let found = get(&client, &uri("2022-01-21T12:00:00%2B07:00", "75400")).await;
    assert_eq!(found.as_array().unwrap().len(), 1);
    for miss in [
        uri("2022-01-22T05:00:01Z", "75400"),
        uri("2022-01-21T05:00:00Z", "75401"),
    ] {
        assert_eq!(get(&client, &miss).await, json!([]), "{miss}");
    }
    let other = sibling(&client, "other@example.com").await;
    assert_eq!(
        get(&other, &uri("2022-01-21T05:00:00Z", "75400")).await,
        json!([])
    );
}

#[tokio::test]
async fn the_summary_counts_every_transaction_not_just_one_page() {
    let client = test_app().await;
    for day in 0..120 {
        let month = if day < 60 { "11" } else { "12" };
        save(
            &client,
            json!({ "date": format!("2026-{month}-15T05:00:00Z"), "amount": 10 + day,
                    "category": "cat_food", "merchant": "Warung" }),
        )
        .await;
    }
    // Late on 30 November in UTC is already December in Jakarta.
    save(
        &client,
        json!({ "date": "2026-11-30T20:00:00Z", "amount": 5000, "category": "cat_salary" }),
    )
    .await;

    let first = get(&client, "/api/transactions").await;
    assert_eq!(first.as_array().unwrap().len(), 100);
    let rest = get(&client, "/api/transactions?offset=100").await;
    assert_eq!(rest.as_array().unwrap().len(), 21);

    let summary = get(&client, "/api/transactions/summary?utc_offset=420").await;
    assert_eq!(summary["count"], 121);
    assert_eq!(
        summary["spent"],
        (0..120).map(|d| f64::from(10 + d)).sum::<f64>()
    );
    assert_eq!(summary["received"], 5000.0);
    assert_eq!(summary["months"][0]["month"], "2026-12");
    assert_eq!(summary["months"][0]["count"], 61);
    let utc = get(&client, "/api/transactions/summary").await;
    assert_eq!(utc["months"][0]["count"], 60);
    // The same filters as the list.
    let income = get(&client, "/api/transactions/summary?category=cat_salary").await;
    assert_eq!(income["count"], 1);
    let (status, _) = call(
        &client,
        Method::GET,
        "/api/transactions/summary?utc_offset=9999",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
