use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use uangku_api::{AppState, db};

async fn test_app() -> Router {
    let pool = db::connect("sqlite::memory:", 1).await.expect("db");
    uangku_api::app(AppState { pool }, "http://localhost:5173")
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

fn sample(merchant: &str, date: &str, amount: f64) -> Value {
    json!({
        "date": date,
        "amount": amount,
        "category": "cat_food",
        "merchant": merchant,
        "note": "",
        "items": [
            { "name": "Milk", "quantity": 2, "unitPrice": amount / 4.0, "total": amount / 2.0 },
            { "name": "Bread", "total": amount / 2.0 },
        ],
    })
}

#[tokio::test]
async fn health_and_ready() {
    let app = test_app().await;
    let (status, body) = call(&app, Method::GET, "/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    let (status, body) = call(&app, Method::GET, "/ready", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ready");
}

#[tokio::test]
async fn seeds_default_categories() {
    let app = test_app().await;
    let (status, body) = call(&app, Method::GET, "/api/categories", None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(ids.contains(&"cat_food"));
}

#[tokio::test]
async fn category_crud_and_validation() {
    let app = test_app().await;

    let (status, created) = call(
        &app,
        Method::POST,
        "/api/categories",
        Some(json!({ "name": " Health ", "icon": "favorite" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["name"], "Health");
    let id = created["id"].as_str().unwrap().to_string();

    let (status, patched) = call(
        &app,
        Method::PATCH,
        &format!("/api/categories/{id}"),
        Some(json!({ "name": "Wellness" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["name"], "Wellness");
    assert_eq!(patched["icon"], "favorite");

    let (status, body) = call(
        &app,
        Method::POST,
        "/api/categories",
        Some(json!({ "name": "  ", "icon": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "validation");

    let (status, _) = call(&app, Method::DELETE, &format!("/api/categories/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::DELETE, &format!("/api/categories/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cannot_delete_category_in_use() {
    let app = test_app().await;
    call(
        &app,
        Method::POST,
        "/api/transactions",
        Some(sample("Shop", "2026-12-01T10:00:00Z", 10.0)),
    )
    .await;
    let (status, body) = call(&app, Method::DELETE, "/api/categories/cat_food", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "conflict");
}

#[tokio::test]
async fn transaction_create_returns_items_in_order() {
    let app = test_app().await;
    let (status, tx) = call(
        &app,
        Method::POST,
        "/api/transactions",
        Some(sample("Indomaret", "2026-12-01T10:00:00+07:00", 20.0)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(tx["type"], "expense");
    assert_eq!(tx["date"], "2026-12-01T03:00:00.000Z");
    let items = tx["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["name"], "Milk");
    assert_eq!(items[0]["position"], 0);
    assert_eq!(items[1]["name"], "Bread");
    assert_eq!(items[1]["quantity"], 1.0);

    let id = tx["id"].as_str().unwrap();
    let (status, fetched) = call(&app, Method::GET, &format!("/api/transactions/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched, tx);
}

#[tokio::test]
async fn invalid_transactions_are_rejected_without_writes() {
    let app = test_app().await;

    let mut bad_category = sample("A", "2026-12-01T10:00:00Z", 5.0);
    bad_category["category"] = json!("nope");
    let (status, _) = call(&app, Method::POST, "/api/transactions", Some(bad_category)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let mut bad_date = sample("A", "yesterday", 5.0);
    bad_date["note"] = json!("x");
    let (status, _) = call(&app, Method::POST, "/api/transactions", Some(bad_date)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = call(
        &app,
        Method::POST,
        "/api/transactions",
        Some(sample("A", "2026-12-01T10:00:00Z", -1.0)),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let mut bad_item = sample("A", "2026-12-01T10:00:00Z", 5.0);
    bad_item["items"][1]["name"] = json!("");
    let (status, _) = call(&app, Method::POST, "/api/transactions", Some(bad_item)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (_, list) = call(&app, Method::GET, "/api/transactions", None).await;
    assert!(list.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn update_replaces_items_only_when_provided() {
    let app = test_app().await;
    let (_, tx) = call(
        &app,
        Method::POST,
        "/api/transactions",
        Some(sample("Old", "2026-12-01T10:00:00Z", 10.0)),
    )
    .await;
    let id = tx["id"].as_str().unwrap();
    let uri = format!("/api/transactions/{id}");

    let (status, patched) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(json!({ "merchant": "New", "amount": 12.5 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["merchant"], "New");
    assert_eq!(patched["amount"], 12.5);
    assert_eq!(patched["items"].as_array().unwrap().len(), 2);

    let (status, patched) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(json!({ "items": [{ "name": "Rice", "total": 12.5 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = patched["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["name"], "Rice");

    let (status, _) = call(
        &app,
        Method::PATCH,
        &uri,
        Some(json!({ "category": "missing" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, unchanged) = call(&app, Method::GET, &uri, None).await;
    assert_eq!(unchanged["category"], "cat_food");

    let (status, _) = call(
        &app,
        Method::PATCH,
        "/api/transactions/unknown",
        Some(json!({ "note": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn delete_cascades_to_items() {
    let pool = db::connect("sqlite::memory:", 1).await.unwrap();
    let app2 = uangku_api::app(AppState { pool: pool.clone() }, "http://localhost:5173");

    let (_, tx) = call(
        &app2,
        Method::POST,
        "/api/transactions",
        Some(sample("Gone", "2026-12-01T10:00:00Z", 10.0)),
    )
    .await;
    let id = tx["id"].as_str().unwrap();
    let (status, _) = call(
        &app2,
        Method::DELETE,
        &format!("/api/transactions/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM transaction_items")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0);

    let (status, _) = call(&app2, Method::GET, &format!("/api/transactions/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn list_filters_sorts_and_paginates() {
    let app = test_app().await;
    for (merchant, date, amount) in [
        ("Alfamart", "2026-12-01T10:00:00Z", 30.0),
        ("Yogya_100%", "2026-12-02T10:00:00Z", 10.0),
        ("Grab", "2026-12-03T10:00:00Z", 20.0),
    ] {
        let mut body = sample(merchant, date, amount);
        if merchant == "Grab" {
            body["category"] = json!("cat_transport");
        }
        let (status, _) = call(&app, Method::POST, "/api/transactions", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED);
    }

    let merchants = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|t| t["merchant"].as_str().unwrap().to_string())
            .collect()
    };

    let (_, all) = call(&app, Method::GET, "/api/transactions", None).await;
    assert_eq!(merchants(&all), ["Grab", "Yogya_100%", "Alfamart"]);

    let (_, by_amount) = call(
        &app,
        Method::GET,
        "/api/transactions?sort=amount&direction=asc",
        None,
    )
    .await;
    assert_eq!(merchants(&by_amount), ["Yogya_100%", "Grab", "Alfamart"]);

    let (_, searched) = call(&app, Method::GET, "/api/transactions?search=ALFA", None).await;
    assert_eq!(merchants(&searched), ["Alfamart"]);

    let (_, literal) = call(&app, Method::GET, "/api/transactions?search=100%25", None).await;
    assert_eq!(merchants(&literal), ["Yogya_100%"]);

    let (_, wildcard) = call(&app, Method::GET, "/api/transactions?search=%25", None).await;
    assert_eq!(merchants(&wildcard), ["Yogya_100%"]);

    let (_, by_category) = call(
        &app,
        Method::GET,
        "/api/transactions?category=cat_transport",
        None,
    )
    .await;
    assert_eq!(merchants(&by_category), ["Grab"]);

    let (_, page) = call(
        &app,
        Method::GET,
        "/api/transactions?limit=1&offset=1",
        None,
    )
    .await;
    assert_eq!(merchants(&page), ["Yogya_100%"]);
    assert_eq!(page[0]["items"].as_array().unwrap().len(), 2);

    for bad in [
        "/api/transactions?sort=merchant",
        "/api/transactions?direction=up",
        "/api/transactions?limit=0",
        "/api/transactions?limit=501",
        "/api/transactions?type=gift",
    ] {
        let (status, _) = call(&app, Method::GET, bad, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}
