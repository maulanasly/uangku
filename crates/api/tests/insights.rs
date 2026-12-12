mod common;

async fn add(app: &Authed, date: &str, amount: f64, category: &str, kind: &str) -> StatusCode {
    let (status, _) = call(
        app,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "date": date,
            "amount": amount,
            "category": category,
            "merchant": "M",
            "note": "",
            "type": kind,
            "items": [],
        })),
    )
    .await;
    status
}

use axum::http::{Method, StatusCode};
use common::{Authed, call, test_app};
use serde_json::json;

#[tokio::test]
async fn budget_upsert_is_idempotent_per_category() {
    let app = test_app().await;

    let (status, created) = call(
        &app,
        Method::PUT,
        "/api/budgets/cat_food?month=2026-12",
        Some(json!({ "monthlyLimit": 250 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created["categoryId"], "cat_food");
    assert_eq!(created["categoryName"], "Food & Dining");
    assert_eq!(created["monthlyLimit"], 250.0);

    let (status, updated) = call(
        &app,
        Method::PUT,
        "/api/budgets/cat_food?month=2026-12",
        Some(json!({ "monthlyLimit": 300 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["monthlyLimit"], 300.0);
    assert_eq!(updated["id"], created["id"], "upsert keeps the same row");

    let (_, list) = call(&app, Method::GET, "/api/budgets?month=2026-12", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (status, _) = call(
        &app,
        Method::DELETE,
        "/api/budgets/cat_food?month=2026-12",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::DELETE,
        "/api/budgets/cat_food?month=2026-12",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn budget_rejects_unknown_category_and_bad_limit() {
    let app = test_app().await;

    let (status, body) = call(
        &app,
        Method::PUT,
        "/api/budgets/nope?month=2026-12",
        Some(json!({ "monthlyLimit": 10 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "validation");

    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/budgets/cat_food?month=2026-12",
        Some(json!({ "monthlyLimit": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "zero is a valid limit");

    for bad in [-5.0, -0.01] {
        let (status, _) = call(
            &app,
            Method::PUT,
            "/api/budgets/cat_food?month=2026-12",
            Some(json!({ "monthlyLimit": bad })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }

    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/budgets/cat_food?month=2026-12",
        Some(json!({ "limit": 5 })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "unknown fields rejected"
    );
}

#[tokio::test]
async fn spending_buckets_by_day_with_zero_filled_gaps() {
    let app = test_app().await;
    // Inclusive end day, an income row, and a row outside the range.
    assert_eq!(
        add(&app, "2026-12-01T10:00:00Z", 10.0, "cat_food", "expense").await,
        StatusCode::CREATED
    );
    assert_eq!(
        add(
            &app,
            "2026-12-01T20:00:00Z",
            5.0,
            "cat_transport",
            "expense"
        )
        .await,
        StatusCode::CREATED
    );
    assert_eq!(
        add(&app, "2026-12-03T23:59:59.999Z", 2.5, "cat_food", "expense").await,
        StatusCode::CREATED
    );
    assert_eq!(
        add(&app, "2026-12-03T12:00:00Z", 100.0, "cat_salary", "income").await,
        StatusCode::CREATED
    );
    assert_eq!(
        add(&app, "2026-12-04T00:00:00Z", 50.0, "cat_food", "expense").await,
        StatusCode::CREATED
    );

    let (status, body) = call(
        &app,
        Method::GET,
        "/api/analytics/spending?from=2026-12-01&to=2026-12-03",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["isDaily"], true);
    assert_eq!(body["total"], 17.5);
    let points = body["points"].as_array().unwrap();
    assert_eq!(points.len(), 3);
    assert_eq!(points[0]["key"], "2026-12-01");
    assert_eq!(points[0]["amount"], 15.0);
    assert_eq!(points[1]["key"], "2026-12-02");
    assert_eq!(points[1]["amount"], 0.0);
    assert_eq!(points[2]["amount"], 2.5);

    let categories = body["categories"].as_array().unwrap();
    assert_eq!(categories.len(), 2);
    assert_eq!(categories[0]["category"], "cat_food");
    assert_eq!(categories[0]["name"], "Food & Dining");
    assert_eq!(categories[0]["amount"], 12.5);
    assert_eq!(categories[1]["name"], "Transportation");
}

#[tokio::test]
async fn spending_uses_monthly_buckets_for_long_ranges() {
    let app = test_app().await;
    add(&app, "2026-01-15T10:00:00Z", 10.0, "cat_food", "expense").await;
    add(&app, "2026-03-01T10:00:00Z", 20.0, "cat_food", "expense").await;
    add(&app, "2026-03-31T10:00:00Z", 5.0, "cat_food", "expense").await;

    let (status, body) = call(
        &app,
        Method::GET,
        "/api/analytics/spending?from=2026-01-01&to=2026-12-31",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["isDaily"], false);
    let points = body["points"].as_array().unwrap();
    assert_eq!(points.len(), 12);
    assert_eq!(points[0], json!({ "key": "2026-01", "amount": 10.0 }));
    assert_eq!(points[1], json!({ "key": "2026-02", "amount": 0.0 }));
    assert_eq!(points[2], json!({ "key": "2026-03", "amount": 25.0 }));
    assert_eq!(body["total"], 35.0);
}

#[tokio::test]
async fn spending_compares_with_the_preceding_period() {
    let app = test_app().await;
    add(&app, "2026-12-02T10:00:00Z", 60.0, "cat_food", "expense").await;
    add(&app, "2026-11-25T10:00:00Z", 40.0, "cat_food", "expense").await;
    add(&app, "2026-10-10T10:00:00Z", 25.0, "cat_food", "expense").await;
    add(&app, "2026-10-01T10:00:00Z", 999.0, "cat_food", "expense").await;

    // Current window 2026-11-04..2026-12-03 (30 days); the preceding window is
    // 2026-10-05..2026-11-03, so only the 25 on 2026-10-10 counts there.
    let (status, body) = call(
        &app,
        Method::GET,
        "/api/analytics/spending?from=2026-11-04&to=2026-12-03",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 100.0);
    assert_eq!(body["previousTotal"], 25.0);

    // Narrow window 2026-11-29..12-03 (5 days): the preceding window is
    // 2026-11-24..2026-11-28, which contains only the 40 spent on 2026-11-25.
    let (_, body) = call(
        &app,
        Method::GET,
        "/api/analytics/spending?from=2026-11-29&to=2026-12-03",
        None,
    )
    .await;
    assert_eq!(body["total"], 60.0);
    assert_eq!(body["previousTotal"], 40.0);
}

#[tokio::test]
async fn spending_rejects_invalid_ranges() {
    let app = test_app().await;
    for query in [
        "/api/analytics/spending",
        "/api/analytics/spending?from=2026-01-01",
        "/api/analytics/spending?from=2026-13-01&to=2026-12-31",
        "/api/analytics/spending?from=2026-12-05&to=2026-12-01",
        "/api/analytics/spending?from=01/12/2026&to=2026-12-31",
    ] {
        let (status, _) = call(&app, Method::GET, query, None).await;
        assert!(
            status == StatusCode::UNPROCESSABLE_ENTITY || status == StatusCode::BAD_REQUEST,
            "{query} returned {status}"
        );
    }
}

#[tokio::test]
async fn deleting_a_category_also_removes_its_budget() {
    let app = test_app().await;
    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/budgets/cat_food?month=2026-12",
        Some(json!({ "monthlyLimit": 100 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = call(&app, Method::DELETE, "/api/categories/cat_food", None).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "a category with only a budget should be deletable: {body:?}"
    );

    let (_, budgets) = call(&app, Method::GET, "/api/budgets?month=2026-12", None).await;
    assert!(budgets.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn budgets_are_listed_in_a_stable_order() {
    let app = test_app().await;
    for id in ["cat_transport", "cat_food"] {
        call(
            &app,
            Method::PUT,
            &format!("/api/budgets/{id}?month=2026-12"),
            Some(json!({ "monthlyLimit": 10 })),
        )
        .await;
    }
    fn names(v: &serde_json::Value) -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|b| b["categoryName"].as_str().unwrap().to_string())
            .collect()
    }
    let (_, budgets) = call(&app, Method::GET, "/api/budgets?month=2026-12", None).await;
    assert_eq!(names(&budgets), ["Food & Dining", "Transportation"]);
}

#[tokio::test]
async fn income_categories_take_no_budget() {
    let app = test_app().await;
    let (status, body) = call(
        &app,
        Method::PUT,
        "/api/budgets/cat_salary?month=2026-12",
        Some(json!({ "monthlyLimit": 10 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("income category"),
        "{body:?}"
    );
}

#[tokio::test]
async fn a_transaction_type_follows_its_category() {
    let app = test_app().await;
    let post = |body: serde_json::Value| call(&app, Method::POST, "/api/transactions", Some(body));

    // No type sent: salary is income, food is spending.
    let (status, salary) = post(json!({
        "date": "2026-12-01T09:00:00Z", "amount": 5000000, "category": "cat_salary"
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "{salary:?}");
    assert_eq!(salary["type"], "income");
    let (_, lunch) = post(json!({
        "date": "2026-12-01T12:00:00Z", "amount": 35000, "category": "cat_food"
    }))
    .await;
    assert_eq!(lunch["type"], "expense");

    // A conflicting type is refused rather than silently counted as spending.
    let (status, body) = post(json!({
        "date": "2026-12-01T12:00:00Z", "amount": 1, "category": "cat_salary", "type": "expense"
    }))
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("income")
    );

    // Moving a transaction to another category moves it to that category's type.
    let id = lunch["id"].as_str().unwrap();
    let (status, moved) = call(
        &app,
        Method::PATCH,
        &format!("/api/transactions/{id}"),
        Some(json!({ "category": "cat_salary" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{moved:?}");
    assert_eq!(moved["type"], "income");

    // Income never counts as spending.
    let (_, spending) = call(
        &app,
        Method::GET,
        "/api/analytics/spending?from=2026-12-01&to=2026-12-31",
        None,
    )
    .await;
    assert_eq!(spending["total"], 0.0, "{spending:?}");
}

#[tokio::test]
async fn changing_a_category_kind_moves_its_transactions() {
    let app = test_app().await;
    let (status, created) = call(
        &app,
        Method::POST,
        "/api/categories",
        Some(json!({ "name": "Side jobs", "icon": "work", "kind": "income" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created:?}");
    assert_eq!(created["kind"], "income");
    let category = created["id"].as_str().unwrap().to_string();
    let (_, tx) = call(
        &app,
        Method::POST,
        "/api/transactions",
        Some(json!({ "date": "2026-12-02T09:00:00Z", "amount": 250000, "category": category })),
    )
    .await;
    assert_eq!(tx["type"], "income");

    let (status, updated) = call(
        &app,
        Method::PATCH,
        &format!("/api/categories/{category}"),
        Some(json!({ "kind": "expense" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["kind"], "expense");
    let (_, reread) = call(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", tx["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(reread["type"], "expense");

    let (status, _) = call(
        &app,
        Method::POST,
        "/api/categories",
        Some(json!({ "name": "Bad", "icon": "x", "kind": "savings" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn budget_versions_preserve_past_months() {
    let app = test_app().await;

    for (month, limit) in [("2026-10", 100.0), ("2026-12", 150.0)] {
        let uri = format!("/api/budgets/cat_food?month={month}");
        let (status, _) = call(
            &app,
            Method::PUT,
            &uri,
            Some(json!({ "monthlyLimit": limit })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{month}");
    }

    async fn limit_in(app: &Authed, month: &str) -> Option<f64> {
        let (status, list) = call(
            app,
            Method::GET,
            &format!("/api/budgets?month={month}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        list.as_array()
            .unwrap()
            .iter()
            .find(|b| b["categoryId"] == "cat_food")
            .map(|b| b["monthlyLimit"].as_f64().unwrap())
    }

    assert_eq!(
        limit_in(&app, "2026-09").await,
        None,
        "before the first version"
    );
    assert_eq!(limit_in(&app, "2026-10").await, Some(100.0));
    assert_eq!(
        limit_in(&app, "2026-11").await,
        Some(100.0),
        "carries forward"
    );
    assert_eq!(limit_in(&app, "2026-12").await, Some(150.0));
    assert_eq!(
        limit_in(&app, "2027-06").await,
        Some(150.0),
        "latest version"
    );

    // Removing from January onward must not rewrite December.
    let (status, _) = call(
        &app,
        Method::DELETE,
        "/api/budgets/cat_food?month=2027-01",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(limit_in(&app, "2027-01").await, None);
    assert_eq!(limit_in(&app, "2026-12").await, Some(150.0));
    assert_eq!(limit_in(&app, "2026-10").await, Some(100.0));

    let (status, _) = call(
        &app,
        Method::DELETE,
        "/api/budgets/cat_food?month=2027-01",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "already removed");
}

#[tokio::test]
async fn budget_month_is_validated() {
    let app = test_app().await;
    for month in [
        "2026-13",
        "2026-00",
        "26-12",
        "2026-1",
        "december",
        "2026-12-01",
    ] {
        let uri = format!("/api/budgets?month={month}");
        let (status, body) = call(&app, Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{month}: {body}");
    }
}
