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
    assert_eq!(food["items"][0]["name"], "Roti Tawar");
    // November's purchase is outside the range.
    assert_eq!(food["items"][1]["name"], "Le Minerale 600 ml");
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
    assert_eq!(names, ["Le Minerale 600 ml", "Roti Tawar", "Shell Super"]);
    assert_eq!(all[0]["purchaseCount"], 3);
    assert_eq!(all[0]["latestUnitPrice"], 3500.0);
    assert_eq!(all[0]["lastMerchant"], "Indomaret");
    assert_eq!(all[0]["size"], "600 ml");
    assert_eq!(all[0]["perBasis"], "100 ml");
    assert_eq!(all[0]["latestPerHundred"].as_f64().unwrap().round(), 583.0);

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
    assert_eq!(history["name"], "Le Minerale 600 ml");
    assert_eq!(history["size"], "600 ml");
    assert_eq!(history["perBasis"], "100 ml");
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

#[tokio::test]
async fn abbreviated_printings_join_the_same_product() {
    let client = test_app().await;
    for (date, merchant, name) in [
        (
            "2026-12-01",
            "BARAT-JAKARTA UTARA Indimaret",
            "KNZLER SNGLES KJU 65",
        ),
        ("2026-12-08", "Alfamart", "KANZLER SINGLES KEJU 65G"),
    ] {
        buy(
            &client,
            date,
            merchant,
            "cat_food",
            json!([{ "name": name, "quantity": 1, "unitPrice": 8700, "total": 8700 }]),
        )
        .await;
    }
    let (_, found) = call(&client, Method::GET, "/api/prices?search=knzler", None).await;
    assert_eq!(found.as_array().unwrap().len(), 1, "{found:?}");
    assert_eq!(found[0]["name"], "Kanzler Singles Keju 65 g");
    assert_eq!(found[0]["purchaseCount"], 2);

    let (status, history) = call(
        &client,
        Method::GET,
        "/api/prices/history?name=Kanzler%20Singles%20Keju%2065%20g",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{history:?}");
    let printed: Vec<&str> = history["printedAs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert_eq!(
        printed,
        ["KNZLER SNGLES KJU 65", "KANZLER SINGLES KEJU 65G"]
    );
    let shops: Vec<&str> = history["merchants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["merchant"].as_str().unwrap())
        .collect();
    assert_eq!(
        shops,
        ["Alfamart", "Indomaret"],
        "the misspelled shop compares as Indomaret"
    );
}

#[tokio::test]
async fn the_latest_price_listed_is_the_regular_one() {
    let client = test_app().await;
    buy(
        &client,
        "2026-12-01",
        "Alfamart",
        "cat_food",
        json!([{ "name": "LE MINERALE 600ML", "quantity": 1, "unitPrice": 3600, "total": 3600 }]),
    )
    .await;
    buy(
        &client,
        "2026-12-08",
        "Indomaret",
        "cat_food",
        json!([{ "name": "LE MINERALE 600ML PROMO", "quantity": 3, "unitPrice": 2900, "total": 8700 }]),
    )
    .await;
    let (_, list) = call(&client, Method::GET, "/api/prices", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["purchaseCount"], 2);
    assert_eq!(list[0]["latestUnitPrice"], 3600.0, "not the promotion");
    assert_eq!(
        list[0]["lastMerchant"], "Indomaret",
        "the last visit is still the last visit"
    );
}

#[tokio::test]
async fn trends_compare_the_same_shop_and_leave_out_promotions_and_other_accounts() {
    let client = test_app().await;
    let goods = [
        ("LE MINERALE 600ML", 3300.0, 3500.0),
        ("POP MIE AYAM 75G", 5000.0, 5500.0),
        ("KNZLER SNGLES KJU 65", 9000.0, 8700.0),
    ];
    for (date, recent) in [("2026-07-15", false), ("2026-12-01", true)] {
        for (name, before, now) in goods {
            let price = if recent { now } else { before };
            buy(
                &client,
                date,
                "Indomaret",
                "cat_food",
                json!([{ "name": name, "quantity": 1, "unitPrice": price, "total": price }]),
            )
            .await;
        }
    }
    // Neither a promotion nor another shop moves the comparison.
    buy(
        &client,
        "2026-12-02",
        "Indomaret",
        "cat_food",
        json!([{ "name": "LE MINERALE 600ML PROMO", "quantity": 1, "unitPrice": 1000, "total": 1000 }]),
    )
    .await;
    buy(
        &client,
        "2026-12-03",
        "Alfamart",
        "cat_food",
        json!([{ "name": "LE MINERALE 600ML", "quantity": 1, "unitPrice": 9000, "total": 9000 }]),
    )
    .await;

    let uri = "/api/prices/trends?months=3&to=2026-12-10";
    let (status, trends) = call(&client, Method::GET, uri, None).await;
    assert_eq!(status, StatusCode::OK, "{trends:?}");
    assert_eq!(trends["compared"], 3);
    assert_eq!(trends["up"][0]["name"], "Pop Mie Ayam 75 g");
    assert!((trends["up"][0]["change"].as_f64().unwrap() - 0.1).abs() < 1e-9);
    assert_eq!(trends["up"][1]["name"], "Le Minerale 600 ml");
    assert_eq!(trends["up"][1]["now"], 3500.0);
    assert_eq!(trends["down"][0]["name"], "Kanzler Singles Keju 65 g");
    let change = trends["basket"]["change"].as_f64().unwrap();
    assert!(
        (change - (17_700.0 / 17_300.0 - 1.0)).abs() < 1e-9,
        "{change}"
    );

    // With nothing bought in the recent window there is nothing to compare.
    let (_, later) = call(
        &client,
        Method::GET,
        "/api/prices/trends?months=3&to=2027-04-30",
        None,
    )
    .await;
    assert_eq!(later["compared"], 0);
    assert!(later["basket"].is_null());

    let (status, _) = call(&client, Method::GET, "/api/prices/trends?months=4", None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let other = sibling(&client, "other@example.com").await;
    let (_, trends) = call(&other, Method::GET, uri, None).await;
    assert_eq!(trends["compared"], 0);
}
