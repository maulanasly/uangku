mod common;

use axum::http::{Method, StatusCode, header};
use serde_json::json;
use tower::ServiceExt;

use common::{EMAIL, PASSWORD, anonymous_app, call, send, send_with_ip, sibling, test_app};

async fn login(app: &axum::Router, email: &str, password: &str) -> common::Sent {
    send(
        app,
        Method::POST,
        "/api/auth/login",
        Some(json!({ "email": email, "password": password })),
        None,
    )
    .await
}

fn token_of(sent: &common::Sent) -> String {
    sent.cookie
        .as_ref()
        .expect("session cookie")
        .strip_prefix("uangku_session=")
        .expect("cookie name")
        .to_string()
}

#[tokio::test]
async fn register_returns_user_and_a_hardened_cookie() {
    let (app, pool) = anonymous_app().await;
    let sent = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "  User@Example.COM  ", "password": PASSWORD })),
        None,
    )
    .await;

    assert_eq!(sent.status, StatusCode::CREATED);
    assert_eq!(
        sent.body["email"], "user@example.com",
        "email is normalised"
    );
    assert!(sent.body["id"].as_str().is_some_and(|id| !id.is_empty()));

    let cookie = sent.cookie.expect("cookie");
    assert!(cookie.starts_with("uangku_session="));
    assert!(!cookie.ends_with('='));
    // The raw token must never be stored.
    let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_ne!(stored[0], cookie.trim_start_matches("uangku_session="));
    assert_eq!(stored[0].len(), 64, "sha-256 hex digest");
}

#[tokio::test]
async fn register_seeds_default_categories_per_user() {
    let client = test_app().await;
    let (status, body) = call(&client, Method::GET, "/api/categories", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 3);

    let other = sibling(&client, "second@example.com").await;
    let (_, other_body) = call(&other, Method::GET, "/api/categories", None).await;
    let ids = |v: &serde_json::Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        ids(&body),
        ids(&other_body),
        "same seeded ids, separate rows"
    );
}

#[tokio::test]
async fn register_rejects_invalid_input() {
    let (app, _) = anonymous_app().await;

    for body in [
        json!({ "email": "not-an-email", "password": PASSWORD }),
        json!({ "email": "user@localhost", "password": PASSWORD }),
        json!({ "email": "a@b.com", "password": "short" }),
        json!({ "email": "", "password": PASSWORD }),
        json!({ "email": "a@b.com", "password": PASSWORD, "currency": "BTC" }),
    ] {
        let sent = send(
            &app,
            Method::POST,
            "/api/auth/register",
            Some(body.clone()),
            None,
        )
        .await;
        assert_eq!(
            sent.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "expected rejection for {body}"
        );
        assert_eq!(sent.body["error"]["code"], "validation");
    }

    let sent = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "user@example.com", "password": PASSWORD, "admin": true })),
        None,
    )
    .await;
    assert_eq!(sent.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn duplicate_email_is_a_conflict_case_insensitively() {
    let (app, _) = anonymous_app().await;
    let first = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": EMAIL, "password": PASSWORD })),
        None,
    )
    .await;
    assert_eq!(first.status, StatusCode::CREATED);

    let second = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "USER@EXAMPLE.COM", "password": PASSWORD })),
        None,
    )
    .await;
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.body["error"]["code"], "conflict");
}

#[tokio::test]
async fn login_logout_and_me() {
    let (app, _) = anonymous_app().await;
    let registered = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": EMAIL, "password": PASSWORD })),
        None,
    )
    .await;
    let token = token_of(&registered);

    let me = send(&app, Method::GET, "/api/auth/me", None, Some(&token)).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["email"], EMAIL);

    let logged_in = login(&app, EMAIL, PASSWORD).await;
    assert_eq!(logged_in.status, StatusCode::OK);
    let second_token = token_of(&logged_in);
    assert_ne!(second_token, token, "each login creates a new session");

    let logged_out = send(
        &app,
        Method::POST,
        "/api/auth/logout",
        None,
        Some(&second_token),
    )
    .await;
    assert_eq!(logged_out.status, StatusCode::NO_CONTENT);
    assert!(
        logged_out.cookie.as_deref().is_none_or(|c| c.is_empty()),
        "logout clears the cookie"
    );

    let after = send(&app, Method::GET, "/api/auth/me", None, Some(&second_token)).await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);

    // The first session is untouched.
    let still_valid = send(&app, Method::GET, "/api/auth/me", None, Some(&token)).await;
    assert_eq!(still_valid.status, StatusCode::OK);
}

#[tokio::test]
async fn login_failures_do_not_reveal_accounts() {
    let (app, _) = anonymous_app().await;
    send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": EMAIL, "password": PASSWORD })),
        None,
    )
    .await;

    let wrong = login(&app, EMAIL, "not the right password").await;
    let unknown = login(&app, "nobody@example.com", PASSWORD).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.body, unknown.body, "same message for both cases");
    assert_eq!(wrong.body["error"]["code"], "unauthorized");
}

#[tokio::test]
async fn protected_endpoints_require_a_session() {
    let (app, _) = anonymous_app().await;
    for (method, uri) in [
        (Method::GET, "/api/categories"),
        (Method::POST, "/api/categories"),
        (Method::GET, "/api/transactions"),
        (Method::GET, "/api/budgets"),
        (
            Method::GET,
            "/api/analytics/spending?from=2026-12-01&to=2026-12-31",
        ),
        (Method::GET, "/api/auth/me"),
    ] {
        let sent = send(&app, method.clone(), uri, None, None).await;
        assert_eq!(sent.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }

    // Public endpoints stay public.
    for uri in ["/health", "/ready"] {
        let sent = send(&app, Method::GET, uri, None, None).await;
        assert_eq!(sent.status, StatusCode::OK, "{uri}");
    }
}

#[tokio::test]
async fn expired_sessions_are_rejected() {
    let client = test_app().await;
    sqlx::query("UPDATE sessions SET expires_at = ?")
        .bind("2000-01-01T00:00:00.000Z")
        .execute(&client.pool)
        .await
        .unwrap();

    let sent = send(
        &client.app,
        Method::GET,
        "/api/auth/me",
        None,
        Some(&client.token),
    )
    .await;
    assert_eq!(sent.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_session_cookie_authenticates_without_a_bearer_token() {
    let client = test_app().await;
    let response = client
        .app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .method(Method::GET)
                .uri("/api/auth/me")
                .header(
                    header::COOKIE,
                    format!("other=1; uangku_session={}", client.token),
                )
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn users_cannot_read_or_change_each_others_data() {
    let alice = test_app().await;
    let bob = sibling(&alice, "bob@example.com").await;

    let (status, tx) = call(
        &alice,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "date": "2026-12-01T10:00:00Z",
            "amount": 42.0,
            "category": "cat_food",
            "merchant": "Alice Shop",
            "note": "private",
            "items": [{ "name": "Secret", "total": 42.0 }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let id = tx["id"].as_str().unwrap();

    let (_, bob_list) = call(&bob, Method::GET, "/api/transactions", None).await;
    assert!(bob_list.as_array().unwrap().is_empty(), "list is scoped");
    let (_, bob_spending) = call(
        &bob,
        Method::GET,
        "/api/analytics/spending?from=2026-12-01&to=2026-12-31",
        None,
    )
    .await;
    assert_eq!(bob_spending["total"], 0.0);

    let path = format!("/api/transactions/{id}");
    let (status, _) = call(&bob, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &bob,
        Method::PATCH,
        &path,
        Some(json!({ "note": "hijack" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&bob, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, alice_tx) = call(&alice, Method::GET, &path, None).await;
    assert_eq!(alice_tx["note"], "private", "owner data is unchanged");

    // Category and budget rows are per user too.
    let (status, _) = call(&bob, Method::DELETE, "/api/categories/cat_food", None).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "bob deletes only his own category"
    );
    let (status, _) = call(&alice, Method::GET, "/api/categories", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, alice_categories) = call(&alice, Method::GET, "/api/categories", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        alice_categories
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "cat_food"),
        "alice keeps her seeded category"
    );
}

#[tokio::test]
async fn repeated_login_attempts_are_rate_limited() {
    let (app, _) = anonymous_app().await;
    let body = || Some(json!({ "email": EMAIL, "password": "wrong password" }));

    for attempt in 1..=10 {
        let sent = send(&app, Method::POST, "/api/auth/login", body(), None).await;
        assert_eq!(sent.status, StatusCode::UNAUTHORIZED, "attempt {attempt}");
    }

    let blocked = send(&app, Method::POST, "/api/auth/login", body(), None).await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(blocked.body["error"]["code"], "rate_limited");
    let retry_after = blocked
        .headers
        .get(header::RETRY_AFTER)
        .expect("Retry-After header");
    let seconds: u64 = retry_after.to_str().unwrap().parse().unwrap();
    assert!((1..=300).contains(&seconds));

    // A different client is unaffected.
    let other = send_with_ip(
        &app,
        Method::POST,
        "/api/auth/login",
        body(),
        None,
        Some("203.0.113.9"),
    )
    .await;
    assert_eq!(other.status, StatusCode::UNAUTHORIZED, "separate bucket");
}

#[tokio::test]
async fn rate_limiting_also_covers_registration() {
    let (app, _) = anonymous_app().await;
    for attempt in 1..=10 {
        let sent = send(
            &app,
            Method::POST,
            "/api/auth/register",
            Some(json!({ "email": format!("user{attempt}@example.com"), "password": PASSWORD })),
            None,
        )
        .await;
        assert_eq!(sent.status, StatusCode::CREATED, "attempt {attempt}");
    }
    let blocked = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "late@example.com", "password": PASSWORD })),
        None,
    )
    .await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn forwarded_header_is_ignored_unless_the_proxy_is_trusted() {
    let pool = uangku_api::db::connect("sqlite::memory:", 1).await.unwrap();
    let app = uangku_api::app(uangku_api::AppState::new(pool), common::ORIGIN);
    let body = || Some(json!({ "email": EMAIL, "password": "wrong password" }));

    // Rotating spoofed addresses must not reset the limit.
    for attempt in 1..=10 {
        let ip = format!("198.51.100.{attempt}");
        let sent = send_with_ip(
            &app,
            Method::POST,
            "/api/auth/login",
            body(),
            None,
            Some(&ip),
        )
        .await;
        assert_eq!(sent.status, StatusCode::UNAUTHORIZED, "attempt {attempt}");
    }
    let blocked = send_with_ip(
        &app,
        Method::POST,
        "/api/auth/login",
        body(),
        None,
        Some("198.51.100.99"),
    )
    .await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn preferences_default_update_and_validate() {
    let client = test_app().await;
    let (status, me) = call(&client, Method::GET, "/api/auth/me", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["currency"], "$");
    assert_eq!(me["theme"], "system");

    let (status, me) = call(
        &client,
        Method::PATCH,
        "/api/auth/me",
        Some(json!({ "currency": "Rp", "theme": "dark" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["currency"], "Rp");
    assert_eq!(me["theme"], "dark");

    for bad in [
        json!({ "currency": "BTC" }),
        json!({ "theme": "sepia" }),
        json!({ "email": "x@y.z" }),
    ] {
        let (status, _) = call(&client, Method::PATCH, "/api/auth/me", Some(bad.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }

    // Preferences belong to the account, not the session.
    let other = sibling(&client, "other@example.com").await;
    let (_, other_me) = call(&other, Method::GET, "/api/auth/me", None).await;
    assert_eq!(other_me["currency"], "$");
}

#[tokio::test]
async fn session_tokens_carry_256_bits() {
    let client = test_app().await;
    assert_eq!(client.token.len(), 64);
    assert!(client.token.chars().all(|c| c.is_ascii_hexdigit()));
}

#[tokio::test]
async fn register_stores_the_chosen_currency() {
    let (app, _) = anonymous_app().await;
    let sent = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "rupiah@example.com", "password": PASSWORD, "currency": "Rp" })),
        None,
    )
    .await;
    assert_eq!(sent.status, StatusCode::CREATED, "{:?}", sent.body);
    assert_eq!(sent.body["currency"], "Rp");

    // Older clients that send no currency still get the column default.
    let sent = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "dollar@example.com", "password": PASSWORD })),
        None,
    )
    .await;
    assert_eq!(sent.body["currency"], "$");
}
