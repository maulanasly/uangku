mod common;

use axum::http::{Method, StatusCode};
use common::{Authed, call, sibling, test_app};
use serde_json::{Value, json};

async fn new_list(client: &Authed, name: &str, items: Value) -> Value {
    let (status, body) = call(
        client,
        Method::POST,
        "/api/shopping-lists",
        Some(json!({ "name": name, "items": items })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
    body
}

fn item_id(list: &Value, name: &str) -> String {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == name)
        .unwrap_or_else(|| panic!("{name} not in {list:?}"))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn expense(amount: f64, items: Value) -> Value {
    json!({
        "date": "2026-12-09T10:00:00Z",
        "amount": amount,
        "category": "cat_food",
        "merchant": "Superindo",
        "items": items,
    })
}

#[tokio::test]
async fn creates_a_list_with_items_in_order_and_totals() {
    let client = test_app().await;
    let list = new_list(
        &client,
        "  Weekend groceries ",
        json!([
            { "name": "Milk", "quantity": 2, "unitPrice": 18000 },
            { "name": "Bread" },
            { "name": "Eggs", "total": 27500 },
        ]),
    )
    .await;

    assert_eq!(list["name"], "Weekend groceries");
    assert_eq!(list["completed"], false);
    assert_eq!(list["itemCount"], 3);
    assert_eq!(list["checkedCount"], 0);
    // 2 x 18,000 + unpriced bread + eggs with only a total.
    assert_eq!(list["estimatedTotal"], 63_500.0);
    let names: Vec<&str> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Milk", "Bread", "Eggs"]);
    assert_eq!(list["items"][0]["total"], 36_000.0);
    assert_eq!(list["items"][1]["total"], 0.0);

    let (status, all) = call(&client, Method::GET, "/api/shopping-lists", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all.as_array().unwrap().len(), 1);
    assert_eq!(all[0]["estimatedTotal"], 63_500.0);
}

#[tokio::test]
async fn edits_checks_and_removes_items() {
    let client = test_app().await;
    let list = new_list(
        &client,
        "Trip",
        json!([{ "name": "Milk", "quantity": 1, "unitPrice": 18000 }, { "name": "Bread" }]),
    )
    .await;
    let id = list["id"].as_str().unwrap();
    let milk = item_id(&list, "Milk");
    let uri = format!("/api/shopping-lists/{id}/items/{milk}");

    // Quantity changes recompute the line total from the unit price.
    let (status, list) = call(
        &client,
        Method::PATCH,
        &uri,
        Some(json!({ "name": "Milk 2L", "quantity": 3, "checked": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list:?}");
    assert_eq!(list["items"][0]["name"], "Milk 2L");
    assert_eq!(list["items"][0]["total"], 54_000.0);
    assert_eq!(list["checkedCount"], 1);

    // An explicit null clears the price and keeps the last total as an estimate.
    let (_, list) = call(
        &client,
        Method::PATCH,
        &uri,
        Some(json!({ "unitPrice": null })),
    )
    .await;
    assert!(list["items"][0]["unitPrice"].is_null());
    assert_eq!(list["items"][0]["total"], 54_000.0);

    let (status, _) = call(&client, Method::PATCH, &uri, Some(json!({ "quantity": 0 }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, list) = call(&client, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["itemCount"], 1);
    let (status, _) = call(&client, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn adds_items_after_the_last_position() {
    let client = test_app().await;
    let list = new_list(&client, "Trip", json!([{ "name": "Milk" }])).await;
    let id = list["id"].as_str().unwrap();
    let (status, list) = call(
        &client,
        Method::POST,
        &format!("/api/shopping-lists/{id}/items"),
        Some(json!({ "items": [{ "name": "Tea", "unitPrice": 5000 }, { "name": "Sugar" }] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{list:?}");
    let positions: Vec<i64> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["position"].as_i64().unwrap())
        .collect();
    assert_eq!(positions, [0, 1, 2]);
    assert_eq!(list["items"][2]["name"], "Sugar");

    let (status, _) = call(
        &client,
        Method::POST,
        &format!("/api/shopping-lists/{id}/items"),
        Some(json!({ "items": [{ "name": "   " }] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn checkout_saves_the_expense_and_removes_bought_items_together() {
    let client = test_app().await;
    let list = new_list(
        &client,
        "Trip",
        json!([
            { "name": "Milk", "quantity": 2, "unitPrice": 18000 },
            { "name": "Bread", "unitPrice": 15000 },
        ]),
    )
    .await;
    let id = list["id"].as_str().unwrap().to_string();
    let milk = item_id(&list, "Milk");

    let (status, result) = call(
        &client,
        Method::POST,
        &format!("/api/shopping-lists/{id}/checkout"),
        Some(json!({
            "itemIds": [milk],
            "transaction": expense(36000.0, json!([{ "name": "Milk", "quantity": 2, "unitPrice": 18000, "total": 36000 }])),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{result:?}");
    assert_eq!(result["transaction"]["amount"], 36_000.0);
    assert_eq!(result["transaction"]["items"][0]["name"], "Milk");
    assert_eq!(result["list"]["itemCount"], 1);
    assert_eq!(result["list"]["completed"], false, "bread is still to buy");

    let bread = item_id(&result["list"], "Bread");
    let (status, result) = call(
        &client,
        Method::POST,
        &format!("/api/shopping-lists/{id}/checkout"),
        Some(json!({ "itemIds": [bread], "transaction": expense(15000.0, json!([])) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(result["list"]["itemCount"], 0);
    assert_eq!(result["list"]["completed"], true);

    let (_, transactions) = call(&client, Method::GET, "/api/transactions", None).await;
    assert_eq!(transactions.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_failed_checkout_changes_nothing() {
    let client = test_app().await;
    let list = new_list(
        &client,
        "Trip",
        json!([{ "name": "Milk", "unitPrice": 18000 }]),
    )
    .await;
    let id = list["id"].as_str().unwrap().to_string();
    let milk = item_id(&list, "Milk");

    // A stale item id: the expense must not be saved and Milk must stay.
    let (status, body) = call(
        &client,
        Method::POST,
        &format!("/api/shopping-lists/{id}/checkout"),
        Some(json!({ "itemIds": [milk, "gone"], "transaction": expense(18000.0, json!([])) })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body:?}");

    // An invalid transaction (unknown category) also rolls back the item removal.
    let mut bad = expense(18000.0, json!([]));
    bad["category"] = json!("cat_missing");
    let (status, _) = call(
        &client,
        Method::POST,
        &format!("/api/shopping-lists/{id}/checkout"),
        Some(json!({ "itemIds": [milk], "transaction": bad })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, list) = call(
        &client,
        Method::GET,
        &format!("/api/shopping-lists/{id}"),
        None,
    )
    .await;
    assert_eq!(list["itemCount"], 1);
    let (_, transactions) = call(&client, Method::GET, "/api/transactions", None).await;
    assert!(transactions.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn renames_completes_and_deletes_lists() {
    let client = test_app().await;
    let list = new_list(&client, "Trip", json!([{ "name": "Milk" }])).await;
    let uri = format!("/api/shopping-lists/{}", list["id"].as_str().unwrap());

    let (status, list) = call(
        &client,
        Method::PATCH,
        &uri,
        Some(json!({ "name": "Monthly stock-up", "completed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["name"], "Monthly stock-up");
    assert_eq!(list["completed"], true);

    let (status, _) = call(&client, Method::DELETE, &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&client, Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let orphans: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shopping_list_items")
        .fetch_one(&client.pool)
        .await
        .unwrap();
    assert_eq!(orphans, 0, "items are deleted with their list");
}

#[tokio::test]
async fn lists_are_private_to_their_account() {
    let owner = test_app().await;
    let list = new_list(&owner, "Mine", json!([{ "name": "Milk" }])).await;
    let id = list["id"].as_str().unwrap();
    let milk = item_id(&list, "Milk");
    let other = sibling(&owner, "other@example.com").await;

    let (_, all) = call(&other, Method::GET, "/api/shopping-lists", None).await;
    assert!(all.as_array().unwrap().is_empty());
    for (method, uri, body) in [
        (Method::GET, format!("/api/shopping-lists/{id}"), None),
        (
            Method::PATCH,
            format!("/api/shopping-lists/{id}/items/{milk}"),
            Some(json!({ "checked": true })),
        ),
        (
            Method::POST,
            format!("/api/shopping-lists/{id}/items"),
            Some(json!({ "items": [{ "name": "Tea" }] })),
        ),
        (Method::DELETE, format!("/api/shopping-lists/{id}"), None),
    ] {
        let (status, _) = call(&other, method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}
