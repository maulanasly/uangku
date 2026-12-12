mod common;

use axum::http::{Method, StatusCode};
use common::{Authed, call, sibling, test_app};
use serde_json::{Value, json};

async fn buy(client: &Authed, date: &str, merchant: &str, name: &str, price: f64) {
    let (status, body) = call(
        client,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "date": format!("{date}T05:00:00Z"),
            "amount": price,
            "category": "cat_food",
            "merchant": merchant,
            "items": [{ "name": name, "quantity": 1, "unitPrice": price, "total": price }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
}

async fn post(client: &Authed, path: &str, body: Value) -> (StatusCode, Value) {
    call(
        client,
        Method::POST,
        &format!("/api/products/{path}"),
        Some(body),
    )
    .await
}

async fn get(client: &Authed, uri: &str) -> Value {
    let (status, body) = call(client, Method::GET, uri, None).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body:?}");
    body
}

const ABBREVIATED: &str = "Pop Mie Pd Dwr Ayam 75 g";
const FULL: &str = "Pop Mie Pedas Dower Ayam 75 g";

/// One product printed two ways, the full name bought twice, plus a different variant.
async fn seeded() -> Authed {
    let client = test_app().await;
    buy(
        &client,
        "2026-11-01",
        "Indomaret",
        "POP MIE PD.DWR AYM75",
        5200.0,
    )
    .await;
    buy(
        &client,
        "2026-12-01",
        "Alfamart",
        "POP MIE PEDAS DOWER AYAM 75G",
        5400.0,
    )
    .await;
    buy(
        &client,
        "2026-12-08",
        "Alfamart",
        "POP MIE PEDAS DOWER AYAM 75G",
        5600.0,
    )
    .await;
    buy(
        &client,
        "2026-12-08",
        "Alfamart",
        "POP MIE AYAM 75G",
        4900.0,
    )
    .await;
    client
}

#[tokio::test]
async fn a_likely_match_is_suggested_but_never_applied_on_its_own() {
    let client = seeded().await;
    let suggestions = get(&client, "/api/products/suggestions").await;
    assert_eq!(suggestions, json!([{ "name": ABBREVIATED, "into": FULL }]));
    // Three products until the account says otherwise.
    assert_eq!(
        get(&client, "/api/prices").await.as_array().unwrap().len(),
        3
    );
}

#[tokio::test]
async fn merging_joins_the_past_and_can_be_undone() {
    let client = seeded().await;
    let (status, merged) = post(
        &client,
        "merge",
        json!({ "name": ABBREVIATED, "into": FULL }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{merged:?}");
    assert_eq!(merged["name"], FULL);
    assert_eq!(get(&client, "/api/products/suggestions").await, json!([]));

    // Either name opens the one history, across both shops.
    for name in [
        "Pop%20Mie%20Pd%20Dwr%20Ayam%2075%20g",
        "POP%20MIE%20PEDAS%20DOWER%20AYAM%2075G",
    ] {
        let history = get(&client, &format!("/api/prices/history?name={name}")).await;
        assert_eq!(history["name"], FULL);
        assert_eq!(history["points"].as_array().unwrap().len(), 3);
        assert_eq!(history["merged"], json!([ABBREVIATED]));
    }
    let list = get(&client, "/api/prices?search=dwr").await;
    assert_eq!(list[0]["name"], FULL);
    assert_eq!(list[0]["purchaseCount"], 3);
    let top = get(
        &client,
        "/api/analytics/top-items?from=2026-11-01&to=2026-12-31",
    )
    .await;
    assert_eq!(top[0]["items"][0]["name"], FULL);
    assert_eq!(top[0]["items"][0]["total"], 16200.0);

    // Saved transactions keep the printed name.
    let (_, transactions) = call(&client, Method::GET, "/api/transactions", None).await;
    assert!(transactions.to_string().contains("POP MIE PD.DWR AYM75"));

    let undo = "/api/products/merge?name=Pop%20Mie%20Pd%20Dwr%20Ayam%2075%20g";
    let (status, _) = call(&client, Method::DELETE, undo, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        get(&client, "/api/prices").await.as_array().unwrap().len(),
        3
    );
    let (status, _) = call(&client, Method::DELETE, undo, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn saying_not_the_same_stops_the_suggestion_either_way_round() {
    let client = seeded().await;
    let (status, _) = post(
        &client,
        "separate",
        json!({ "name": FULL, "other": ABBREVIATED }),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(get(&client, "/api/products/suggestions").await, json!([]));
    assert_eq!(
        get(&client, "/api/prices").await.as_array().unwrap().len(),
        3
    );
    // Changing your mind still works.
    let (status, _) = post(
        &client,
        "merge",
        json!({ "name": ABBREVIATED, "into": FULL }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_chain_of_merges_ends_at_one_product_and_cannot_loop() {
    let client = test_app().await;
    for name in ["Teh A", "Teh B", "Teh C"] {
        buy(&client, "2026-12-01", "Alfamart", name, 4000.0).await;
    }
    post(
        &client,
        "merge",
        json!({ "name": "Teh A", "into": "Teh B" }),
    )
    .await;
    post(
        &client,
        "merge",
        json!({ "name": "Teh B", "into": "Teh C" }),
    )
    .await;
    let list = get(&client, "/api/prices").await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "Teh C");
    assert_eq!(list[0]["purchaseCount"], 3);
    let (status, body) = post(
        &client,
        "merge",
        json!({ "name": "Teh C", "into": "Teh A" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body:?}");
}

#[tokio::test]
async fn different_sizes_are_refused_even_through_an_unsized_name() {
    let client = test_app().await;
    for name in ["LE MINERALE 600ML", "LE MINERALE 1500ML", "Air Le Minerale"] {
        buy(&client, "2026-12-01", "Alfamart", name, 4000.0).await;
    }
    let (status, _) = post(
        &client,
        "merge",
        json!({ "name": "Le Minerale 600 ml", "into": "Le Minerale 1,5 L" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = post(
        &client,
        "merge",
        json!({ "name": "Le Minerale 600 ml", "into": "Air Le Minerale" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let history = get(&client, "/api/prices/history?name=Air%20Le%20Minerale").await;
    assert_eq!(history["size"], "600 ml", "the known size is used");
    let (status, _) = post(
        &client,
        "merge",
        json!({ "name": "Le Minerale 1,5 L", "into": "Air Le Minerale" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn matches_are_private_to_the_account() {
    let owner = seeded().await;
    post(
        &owner,
        "merge",
        json!({ "name": ABBREVIATED, "into": FULL }),
    )
    .await;
    let other = sibling(&owner, "other@example.com").await;
    buy(
        &other,
        "2026-12-01",
        "Indomaret",
        "POP MIE PD.DWR AYM75",
        5200.0,
    )
    .await;
    assert_eq!(get(&other, "/api/prices").await[0]["name"], ABBREVIATED);
    // Names the account never bought are not found, and nobody else's merge can be undone.
    let (status, _) = post(
        &other,
        "merge",
        json!({ "name": ABBREVIATED, "into": FULL }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &other,
        Method::DELETE,
        "/api/products/merge?name=Pop%20Mie%20Pd%20Dwr%20Ayam%2075%20g",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&owner, Method::GET, "/api/products/suggestions", None).await;
    assert_eq!(status, StatusCode::OK);
}
