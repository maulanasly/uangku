mod common;

use axum::http::{Method, StatusCode};
use common::{Authed, call, sibling, test_app};
use serde_json::{Value, json};

async fn buy(client: &Authed, date: &str, merchant: &str, category: &str, items: Value) {
    let amount: f64 = items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["total"].as_f64().unwrap())
        .sum();
    let (status, body) = call(
        client,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "date": format!("{date}T05:00:00Z"),
            "amount": amount,
            "category": category,
            "merchant": merchant,
            "items": items,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
}

async fn seeded() -> Authed {
    let client = test_app().await;
    buy(
        &client,
        "2026-11-20",
        "Indomaret",
        "cat_food",
        json!([{ "name": "Le Minerale 600ml", "quantity": 3, "total": 9900 }]),
    )
    .await;
    buy(
        &client,
        "2026-12-05",
        "Alfamart",
        "cat_food",
        json!([
            { "name": "LE MINERALE 600ML", "quantity": 1, "unitPrice": 3700, "total": 3700 },
            { "name": "Roti tawar", "quantity": 1, "unitPrice": 15000, "total": 15000 },
        ]),
    )
    .await;
    buy(
        &client,
        "2026-12-09",
        "Indomaret",
        "cat_food",
        json!([{ "name": "Le Minerale 600ml", "quantity": 2, "unitPrice": 3500, "total": 7000 }]),
    )
    .await;
    buy(
        &client,
        "2026-12-04",
        "Shell",
        "cat_transport",
        json!([{ "name": "Shell Super", "quantity": 10, "unitPrice": 13000, "total": 130000 }]),
    )
    .await;
    // Income with an item line never counts as something bought.
    buy(
        &client,
        "2026-12-01",
        "PT Maju",
        "cat_salary",
        json!([{ "name": "Gaji Desember", "quantity": 1, "total": 8500000 }]),
    )
    .await;
    client
}

#[tokio::test]
async fn top_items_rank_spending_per_category_in_the_range() {
    let client = seeded().await;
    let (status, body) = call(
        &client,
        Method::GET,
        "/api/analytics/top-items?from=2026-12-01&to=2026-12-31",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    let categories: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["category"].as_str().unwrap())
        .collect();
    assert_eq!(
        categories,
        ["cat_transport", "cat_food"],
        "income is left out"
    );
    let food = &body[1];
    assert_eq!(food["name"], "Food & Dining");
    assert_eq!(food["items"][0]["name"], "Roti tawar");
    // November's purchase is outside the range.
    assert_eq!(food["items"][1]["name"], "Le Minerale 600ml");
    assert_eq!(food["items"][1]["purchaseCount"], 2);
    assert_eq!(food["items"][1]["total"], 10700.0);
}

#[tokio::test]
async fn price_list_is_most_recent_first_and_searchable() {
    let client = seeded().await;
    let (_, all) = call(&client, Method::GET, "/api/prices", None).await;
    let names: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Le Minerale 600ml", "Roti tawar", "Shell Super"]);
    assert_eq!(all[0]["purchaseCount"], 3);
    assert_eq!(all[0]["latestUnitPrice"], 3500.0);
    assert_eq!(all[0]["lastMerchant"], "Indomaret");

    let (_, found) = call(&client, Method::GET, "/api/prices?search=%20MINERALE", None).await;
    assert_eq!(found.as_array().unwrap().len(), 1);
    let (_, none) = call(&client, Method::GET, "/api/prices?search=gaji", None).await;
    assert!(
        none.as_array().unwrap().is_empty(),
        "income lines are not prices"
    );
}

#[tokio::test]
async fn price_history_compares_merchants() {
    let client = seeded().await;
    let (status, history) = call(
        &client,
        Method::GET,
        "/api/prices/history?name=le%20minerale%20600ML",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history:?}");
    assert_eq!(history["name"], "Le Minerale 600ml");
    let prices: Vec<f64> = history["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["effectiveUnitPrice"].as_f64().unwrap())
        .collect();
    assert_eq!(prices, [3300.0, 3700.0, 3500.0]);
    assert_eq!(history["latest"], 3500.0);
    assert_eq!(history["min"], 3300.0);
    assert_eq!(history["max"], 3700.0);
    assert_eq!(history["merchants"][0]["merchant"], "Indomaret");
    assert_eq!(history["merchants"][0]["averageUnitPrice"], 3400.0);
    assert_eq!(history["merchants"][1]["merchant"], "Alfamart");

    let (status, _) = call(
        &client,
        Method::GET,
        "/api/prices/history?name=caviar",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn spending_reports_income_separately() {
    let client = seeded().await;
    let (_, spending) = call(
        &client,
        Method::GET,
        "/api/analytics/spending?from=2026-12-01&to=2026-12-31",
        None,
    )
    .await;
    assert_eq!(spending["total"], 155700.0);
    assert_eq!(spending["received"], 8500000.0);
}

#[tokio::test]
async fn item_data_is_private_to_its_account() {
    let owner = seeded().await;
    let other = sibling(&owner, "other@example.com").await;
    let (_, prices) = call(&other, Method::GET, "/api/prices", None).await;
    assert!(prices.as_array().unwrap().is_empty());
    let (status, _) = call(
        &other,
        Method::GET,
        "/api/prices/history?name=roti%20tawar",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, top) = call(
        &other,
        Method::GET,
        "/api/analytics/top-items?from=2026-12-01&to=2026-12-31",
        None,
    )
    .await;
    assert!(top.as_array().unwrap().is_empty());
}
