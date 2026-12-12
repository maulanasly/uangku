//! Groups: who can reach what, invites, and the migration that made them possible.

mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{Authed, call, sibling, test_app};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::sqlite::SqlitePoolOptions;
use tower::ServiceExt;

/// A request made in a space.
async fn in_space(
    client: &Authed,
    space: &str,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {}", client.token))
        .header("x-space-id", space);
    if body.is_some() {
        request = request.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or(Body::empty(), |b| Body::from(b.to_string()));
    let response = client
        .app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn ok(client: &Authed, method: Method, uri: &str, body: Option<Value>) -> Value {
    let (status, body) = call(client, method, uri, body).await;
    assert!(status.is_success(), "{uri}: {status} {body:?}");
    body
}

async fn group(owner: &Authed, name: &str) -> String {
    let made = ok(
        owner,
        Method::POST,
        "/api/spaces",
        Some(json!({ "name": name, "currency": "Rp" })),
    )
    .await;
    made["id"].as_str().unwrap().to_string()
}

async fn invite(owner: &Authed, id: &str) -> String {
    let made = ok(
        owner,
        Method::POST,
        &format!("/api/spaces/{id}/invites"),
        None,
    )
    .await;
    made["token"].as_str().unwrap().to_string()
}

async fn accept(client: &Authed, token: &str) -> (StatusCode, Value) {
    call(
        client,
        Method::POST,
        "/api/invites/accept",
        Some(json!({ "token": token })),
    )
    .await
}

fn expense(merchant: &str, amount: f64) -> Value {
    json!({
        "date": "2026-12-01T05:00:00Z", "amount": amount, "category": "cat_food",
        "merchant": merchant, "items": [{ "name": "Nasi goreng", "total": amount }],
    })
}

async fn user_id(client: &Authed) -> String {
    ok(client, Method::GET, "/api/auth/me", None).await["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn members_share_a_group_and_personal_records_stay_apart() {
    let owner = test_app().await;
    let friend = sibling(&owner, "budi@example.com").await;
    ok(
        &owner,
        Method::POST,
        "/api/transactions",
        Some(expense("Private", 1.0)),
    )
    .await;
    let trip = group(&owner, "Bali trip").await;
    let (status, joined) = accept(&friend, &invite(&owner, &trip).await).await;
    assert_eq!(status, StatusCode::OK, "{joined:?}");
    assert_eq!(joined["memberCount"], 2);

    let (status, _) = in_space(
        &friend,
        &trip,
        Method::POST,
        "/api/transactions",
        Some(expense("Warung Made", 90000.0)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, seen) = in_space(&owner, &trip, Method::GET, "/api/transactions", None).await;
    assert_eq!(seen.as_array().unwrap().len(), 1);
    assert_eq!(seen[0]["merchant"], "Warung Made");
    assert_eq!(seen[0]["addedBy"], "budi");
    let uri = format!("/api/transactions/{}", seen[0]["id"].as_str().unwrap());
    let (status, _) = in_space(
        &owner,
        &trip,
        Method::PATCH,
        &uri,
        Some(json!({ "note": "Dinner" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "any member may edit");

    // Neither personal space gained anything, and analytics stay apart too.
    let mine = ok(&owner, Method::GET, "/api/transactions", None).await;
    assert_eq!(mine[0]["merchant"], "Private");
    assert_eq!(mine.as_array().unwrap().len(), 1);
    assert_eq!(
        ok(&friend, Method::GET, "/api/prices", None).await,
        json!([])
    );
    let (_, prices) = in_space(&friend, &trip, Method::GET, "/api/prices", None).await;
    assert_eq!(prices[0]["name"], "Nasi Goreng");

    // A shared shopping list.
    let (_, list) = in_space(
        &owner,
        &trip,
        Method::POST,
        "/api/shopping-lists",
        Some(json!({ "name": "Beach", "items": [{ "name": "Sunscreen" }] })),
    )
    .await;
    let uri = format!(
        "/api/shopping-lists/{}/items/{}",
        list["id"].as_str().unwrap(),
        list["items"][0]["id"].as_str().unwrap()
    );
    let (status, ticked) = in_space(
        &friend,
        &trip,
        Method::PATCH,
        &uri,
        Some(json!({ "checked": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ticked["checkedCount"], 1);

    let spaces = ok(&friend, Method::GET, "/api/spaces", None).await;
    assert_eq!(spaces[0]["personal"], true);
    assert_eq!(spaces[1]["name"], "Bali trip");
    assert_eq!(spaces[1]["role"], "member");
}

#[tokio::test]
async fn outsiders_reach_nothing_in_a_group_or_anyone_elses_personal_space() {
    let owner = test_app().await;
    let outsider = sibling(&owner, "outsider@example.com").await;
    let trip = group(&owner, "Bali trip").await;
    let (_, saved) = in_space(
        &owner,
        &trip,
        Method::POST,
        "/api/transactions",
        Some(expense("Secret", 5.0)),
    )
    .await;
    let tx = saved["id"].as_str().unwrap();
    let (_, list) = in_space(
        &owner,
        &trip,
        Method::POST,
        "/api/shopping-lists",
        Some(json!({ "name": "L", "items": [{ "name": "I" }] })),
    )
    .await;
    let (l, i) = (
        list["id"].as_str().unwrap(),
        list["items"][0]["id"].as_str().unwrap(),
    );
    let personal = user_id(&owner).await;

    let get = Method::GET;
    let calls: Vec<(Method, String, Option<Value>)> = vec![
        (get.clone(), "/api/transactions".into(), None),
        (get.clone(), "/api/transactions/summary".into(), None),
        (
            get.clone(),
            "/api/transactions/similar?date=2026-12-01T05:00:00Z&amount=5".into(),
            None,
        ),
        (
            Method::POST,
            "/api/transactions".into(),
            Some(expense("X", 1.0)),
        ),
        (get.clone(), format!("/api/transactions/{tx}"), None),
        (
            Method::PATCH,
            format!("/api/transactions/{tx}"),
            Some(json!({ "note": "x" })),
        ),
        (Method::DELETE, format!("/api/transactions/{tx}"), None),
        (get.clone(), "/api/categories".into(), None),
        (
            Method::POST,
            "/api/categories".into(),
            Some(json!({ "name": "X", "icon": "x" })),
        ),
        (
            Method::PATCH,
            "/api/categories/cat_food".into(),
            Some(json!({ "name": "X" })),
        ),
        (Method::DELETE, "/api/categories/cat_food".into(), None),
        (get.clone(), "/api/budgets?month=2026-12".into(), None),
        (
            Method::PUT,
            "/api/budgets/cat_food?month=2026-12".into(),
            Some(json!({ "monthlyLimit": 1 })),
        ),
        (
            Method::DELETE,
            "/api/budgets/cat_food?month=2026-12".into(),
            None,
        ),
        (
            get.clone(),
            "/api/analytics/spending?from=2026-12-01&to=2026-12-31".into(),
            None,
        ),
        (
            get.clone(),
            "/api/analytics/top-items?from=2026-12-01&to=2026-12-31".into(),
            None,
        ),
        (get.clone(), "/api/prices".into(), None),
        (get.clone(), "/api/prices/trends".into(), None),
        (
            get.clone(),
            "/api/prices/history?name=Nasi%20goreng".into(),
            None,
        ),
        (get.clone(), "/api/products/suggestions".into(), None),
        (
            Method::POST,
            "/api/products/merge".into(),
            Some(json!({ "name": "A", "into": "B" })),
        ),
        (Method::DELETE, "/api/products/merge?name=A".into(), None),
        (
            Method::POST,
            "/api/products/separate".into(),
            Some(json!({ "name": "A", "other": "B" })),
        ),
        (get.clone(), "/api/shopping-lists".into(), None),
        (
            Method::POST,
            "/api/shopping-lists".into(),
            Some(json!({ "name": "X" })),
        ),
        (get.clone(), format!("/api/shopping-lists/{l}"), None),
        (
            Method::PATCH,
            format!("/api/shopping-lists/{l}"),
            Some(json!({ "name": "X" })),
        ),
        (Method::DELETE, format!("/api/shopping-lists/{l}"), None),
        (
            Method::POST,
            format!("/api/shopping-lists/{l}/items"),
            Some(json!({ "items": [{ "name": "X" }] })),
        ),
        (
            Method::PATCH,
            format!("/api/shopping-lists/{l}/items/{i}"),
            Some(json!({ "checked": true })),
        ),
        (
            Method::DELETE,
            format!("/api/shopping-lists/{l}/items/{i}"),
            None,
        ),
        (
            Method::POST,
            format!("/api/shopping-lists/{l}/checkout"),
            Some(json!({ "itemIds": [i], "transaction": expense("X", 1.0) })),
        ),
    ];
    for space in [trip.as_str(), personal.as_str(), "no-such-space", ""] {
        for (method, uri, body) in &calls {
            let (status, answer) =
                in_space(&outsider, space, method.clone(), uri, body.clone()).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri} in {space:?}");
            assert_eq!(
                answer["error"]["message"], "group not found",
                "{method} {uri}"
            );
        }
    }
    // Managing the group is refused as well.
    for (method, uri, body) in [
        (get, format!("/api/spaces/{trip}"), None),
        (
            Method::PATCH,
            format!("/api/spaces/{trip}"),
            Some(json!({ "name": "X" })),
        ),
        (Method::DELETE, format!("/api/spaces/{trip}"), None),
        (Method::POST, format!("/api/spaces/{trip}/invites"), None),
        (
            Method::DELETE,
            format!("/api/spaces/{trip}/members/{personal}"),
            None,
        ),
        (
            Method::POST,
            format!("/api/spaces/{trip}/owner"),
            Some(json!({ "userId": personal })),
        ),
        (Method::DELETE, format!("/api/spaces/{personal}"), None),
    ] {
        let (status, _) = call(&outsider, method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    // Knowing a record's id is not enough either: the outsider's own space has no such id.
    let (status, _) = call(
        &outsider,
        Method::GET,
        &format!("/api/transactions/{tx}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, still) = in_space(&owner, &trip, Method::GET, "/api/transactions", None).await;
    assert_eq!(still.as_array().unwrap().len(), 1);
    // A personal space cannot be managed as a group, even by its owner.
    let (status, _) = call(
        &owner,
        Method::DELETE,
        &format!("/api/spaces/{personal}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_invite_works_once_and_can_expire_or_be_cancelled() {
    let owner = test_app().await;
    let a = sibling(&owner, "a@example.com").await;
    let b = sibling(&owner, "b@example.com").await;
    let trip = group(&owner, "Trip").await;

    let token = invite(&owner, &trip).await;
    let preview = ok(
        &a,
        Method::POST,
        "/api/invites/preview",
        Some(json!({ "token": token })),
    )
    .await;
    assert_eq!(preview["name"], "Trip");
    assert_eq!(preview["invitedBy"], "user");
    // Opening your own link does not use it up.
    assert_eq!(accept(&owner, &token).await.0, StatusCode::OK);
    assert_eq!(accept(&a, &token).await.0, StatusCode::OK);
    assert_eq!(accept(&b, &token).await.0, StatusCode::NOT_FOUND);

    let expired = invite(&owner, &trip).await;
    sqlx::query(
        "UPDATE space_invites SET expires_at = '2020-01-01T00:00:00.000Z' WHERE used_at IS NULL",
    )
    .execute(&owner.pool)
    .await
    .unwrap();
    assert_eq!(accept(&b, &expired).await.0, StatusCode::NOT_FOUND);

    let cancelled = invite(&owner, &trip).await;
    let detail = ok(&owner, Method::GET, &format!("/api/spaces/{trip}"), None).await;
    let id = detail["invites"][0]["id"].as_str().unwrap();
    ok(
        &owner,
        Method::DELETE,
        &format!("/api/spaces/{trip}/invites/{id}"),
        None,
    )
    .await;
    assert_eq!(accept(&b, &cancelled).await.0, StatusCode::NOT_FOUND);

    // The database never holds a usable token, and members never see invites.
    let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM space_invites")
        .fetch_all(&owner.pool)
        .await
        .unwrap();
    assert!(!stored.contains(&token));
    invite(&owner, &trip).await;
    let seen = ok(&a, Method::GET, &format!("/api/spaces/{trip}"), None).await;
    assert_eq!(seen["invites"], json!([]));
    assert!(
        !seen.to_string().contains("@"),
        "emails stay private: {seen}"
    );
}

#[tokio::test]
async fn leaving_and_removal_end_access_but_keep_history() {
    let owner = test_app().await;
    let friend = sibling(&owner, "friend@example.com").await;
    let trip = group(&owner, "Trip").await;
    accept(&friend, &invite(&owner, &trip).await).await;
    in_space(
        &friend,
        &trip,
        Method::POST,
        "/api/transactions",
        Some(expense("Lunch", 10.0)),
    )
    .await;
    let (me, them) = (user_id(&owner).await, user_id(&friend).await);

    // Members cannot invite, remove others, rename, or delete; the owner cannot walk away.
    for (method, uri, body) in [
        (Method::POST, format!("/api/spaces/{trip}/invites"), None),
        (
            Method::DELETE,
            format!("/api/spaces/{trip}/members/{me}"),
            None,
        ),
        (
            Method::PATCH,
            format!("/api/spaces/{trip}"),
            Some(json!({ "name": "Mine" })),
        ),
        (Method::DELETE, format!("/api/spaces/{trip}"), None),
        (
            Method::POST,
            format!("/api/spaces/{trip}/owner"),
            Some(json!({ "userId": them })),
        ),
    ] {
        let (status, _) = call(&friend, method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let (status, _) = call(
        &owner,
        Method::DELETE,
        &format!("/api/spaces/{trip}/members/{me}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    ok(
        &owner,
        Method::DELETE,
        &format!("/api/spaces/{trip}/members/{them}"),
        None,
    )
    .await;
    let (status, _) = in_space(&friend, &trip, Method::GET, "/api/transactions", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "access ends at once");
    let (_, kept) = in_space(&owner, &trip, Method::GET, "/api/transactions", None).await;
    assert_eq!(kept[0]["merchant"], "Lunch");

    // Back in, made owner, and then the first owner may leave.
    accept(&friend, &invite(&owner, &trip).await).await;
    ok(
        &owner,
        Method::POST,
        &format!("/api/spaces/{trip}/owner"),
        Some(json!({ "userId": them })),
    )
    .await;
    ok(
        &owner,
        Method::DELETE,
        &format!("/api/spaces/{trip}/members/{me}"),
        None,
    )
    .await;
    let detail = ok(&friend, Method::GET, &format!("/api/spaces/{trip}"), None).await;
    assert_eq!(detail["role"], "owner");
    assert_eq!(detail["members"].as_array().unwrap().len(), 1);
    // Handing it to a stranger fails and leaves the owner in place.
    let (status, _) = call(
        &friend,
        Method::POST,
        &format!("/api/spaces/{trip}/owner"),
        Some(json!({ "userId": me })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        ok(&friend, Method::GET, &format!("/api/spaces/{trip}"), None).await["role"],
        "owner"
    );

    ok(
        &friend,
        Method::DELETE,
        &format!("/api/spaces/{trip}"),
        None,
    )
    .await;
    let left: i64 = sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM transactions) + (SELECT COUNT(*) FROM transaction_items) + (SELECT COUNT(*) FROM space_members)")
        .fetch_one(&owner.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn the_migration_keeps_every_existing_record() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    for sql in [
        include_str!("../migrations/0001_init.sql"),
        include_str!("../migrations/0002_user_preferences.sql"),
        include_str!("../migrations/0003_receipt_scans.sql"),
        include_str!("../migrations/0004_category_kind.sql"),
        include_str!("../migrations/0005_product_matches.sql"),
        include_str!("../migrations/0006_item_discount.sql"),
        "INSERT INTO users (id, email, password_hash, created_at) VALUES ('u1', 'a@b.c', 'x', '2026'), ('u2', 'd@e.f', 'x', '2026');
         INSERT INTO categories (user_id, id, name, icon, kind) VALUES ('u1', 'c', 'Food', 'i', 'expense'), ('u2', 'c', 'Pay', 'i', 'income');
         INSERT INTO transactions (user_id, id, date, amount, category, merchant, note, type) VALUES ('u1', 't', 'd', 9, 'c', 'm', 'n', 'expense'), ('u2', 't', 'd', 8, 'c', 'm2', 'n', 'income');
         INSERT INTO transaction_items (user_id, id, transaction_id, name, quantity, unit_price, weight, total, position, discount) VALUES ('u1', 'i', 't', 'Rice', 2, 5, 0.5, 10, 3, 1);
         INSERT INTO budgets (user_id, id, category_id, effective_month, monthly_limit) VALUES ('u1', 'b', 'c', '2026-12', 7);
         INSERT INTO shopping_lists (user_id, id, name, date, completed) VALUES ('u1', 'l', 'L', 'd', 1);
         INSERT INTO shopping_list_items (user_id, id, list_id, name, quantity, unit_price, total, checked, position) VALUES ('u1', 'li', 'l', 'N', 4, 2, 8, 1, 5);
         INSERT INTO product_aliases VALUES ('u1', 'A', 'B', 'd');
         INSERT INTO product_separations VALUES ('u1', 'A', 'C', 'd');
         INSERT INTO receipt_scans (user_id, id, created_at, image_key, image_mime, image_sha256, provider, parsed_json, transaction_id) VALUES ('u1', 's', 'd', 'k', 'm', 'h', 'local', '{}', 't');",
        // As sqlx runs it: in one transaction with foreign keys on.
        "PRAGMA foreign_keys = ON; BEGIN;",
        include_str!("../migrations/0007_spaces.sql"),
        "COMMIT;",
    ] {
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    }
    for (query, expected) in [
        (
            "SELECT group_concat(space_id || id || name || kind, ';') FROM (SELECT * FROM categories ORDER BY space_id)",
            "u1cFoodexpense;u2cPayincome",
        ),
        (
            "SELECT group_concat(space_id || amount || merchant || type || created_by, ';') FROM (SELECT * FROM transactions ORDER BY space_id)",
            "u19.0mexpenseu1;u28.0m2incomeu2",
        ),
        (
            "SELECT space_id || transaction_id || name || quantity || unit_price || weight || total || position || discount FROM transaction_items",
            "u1tRice2.05.00.510.031.0",
        ),
        (
            "SELECT space_id || category_id || effective_month || monthly_limit FROM budgets",
            "u1c2026-127.0",
        ),
        (
            "SELECT space_id || name || completed FROM shopping_lists",
            "u1L1",
        ),
        (
            "SELECT space_id || list_id || name || quantity || unit_price || total || checked || position FROM shopping_list_items",
            "u1lN4.02.08.015",
        ),
        (
            "SELECT space_id || alias_name || product_name FROM product_aliases",
            "u1AB",
        ),
        (
            "SELECT space_id || name_a || name_b FROM product_separations",
            "u1AC",
        ),
        ("SELECT user_id || space_id FROM receipt_scans", "u1u1"),
        (
            "SELECT group_concat(id || personal_of, ';') FROM spaces",
            "u1u1;u2u2",
        ),
        (
            "SELECT CAST(COUNT(*) AS TEXT) FROM sqlite_master WHERE name LIKE 'old_%' OR sql LIKE '%old_%'",
            "0",
        ),
        (
            "SELECT CAST(COUNT(*) AS TEXT) FROM pragma_foreign_key_check",
            "0",
        ),
    ] {
        let found: String = sqlx::query_scalar(query).fetch_one(&pool).await.unwrap();
        assert_eq!(found, expected, "{query}");
    }
    // Deleting an account takes its personal records, and only those.
    sqlx::raw_sql(
        "DELETE FROM transactions WHERE space_id = 'u1'; DELETE FROM users WHERE id = 'u1'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let left: String = sqlx::query_scalar("SELECT group_concat(space_id) FROM categories")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, "u2");
}
