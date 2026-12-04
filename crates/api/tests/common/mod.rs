#![allow(dead_code)]

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tower::ServiceExt;
use uangku_api::{AppState, db};

pub const EMAIL: &str = "user@example.com";
pub const PASSWORD: &str = "correct horse battery";
pub const ORIGIN: &str = "http://localhost:5173";

pub struct Authed {
    pub app: Router,
    pub pool: SqlitePool,
    pub token: String,
}

pub struct Sent {
    pub status: StatusCode,
    pub body: Value,
    pub cookie: Option<String>,
    pub headers: axum::http::HeaderMap,
}

pub async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
    bearer: Option<&str>,
) -> Sent {
    send_with_ip(app, method, uri, body, bearer, None).await
}

/// Like [`send`], optionally reporting a client address (via `X-Forwarded-For`)
/// so rate limiting can be exercised per client.
pub async fn send_with_ip(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
    bearer: Option<&str>,
    client_ip: Option<&str>,
) -> Sent {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(ip) = client_ip {
        builder = builder.header("x-forwarded-for", ip);
    }
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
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
    let headers = response.headers().clone();
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .filter(|v| !v.ends_with('='))
        .map(str::to_string);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Sent {
        status,
        body,
        cookie,
        headers,
    }
}

/// Test state: behind a trusted proxy, so `send_with_ip` can pick the client.
pub fn test_state(pool: SqlitePool) -> AppState {
    AppState {
        trust_proxy: true,
        ..AppState::new(pool)
    }
}

/// A router over a fresh in-memory database, with no session yet.
pub async fn anonymous_app() -> (Router, SqlitePool) {
    let pool = db::connect("sqlite::memory:", 1).await.unwrap();
    let app = uangku_api::app(test_state(pool.clone()), ORIGIN);
    (app, pool)
}

async fn register_token(app: &Router, email: &str, password: &str) -> String {
    let sent = send(
        app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": email, "password": password })),
        None,
    )
    .await;
    assert_eq!(
        sent.status,
        StatusCode::CREATED,
        "register {email}: {:?}",
        sent.body
    );
    sent.cookie
        .expect("register sets the session cookie")
        .strip_prefix("uangku_session=")
        .expect("session cookie name")
        .to_string()
}

/// Registers the default user on a fresh database and returns an authenticated client.
pub async fn test_app() -> Authed {
    let (app, pool) = anonymous_app().await;
    let token = register_token(&app, EMAIL, PASSWORD).await;
    Authed { app, pool, token }
}

/// A second account on the same database, for isolation tests.
pub async fn sibling(client: &Authed, email: &str) -> Authed {
    let app = uangku_api::app(test_state(client.pool.clone()), ORIGIN);
    let token = register_token(&app, email, PASSWORD).await;
    Authed {
        app,
        pool: client.pool.clone(),
        token,
    }
}

/// A client whose OCR provider replays `text` instead of calling a network service.
pub async fn client_with_ocr(text: &str) -> Authed {
    let pool = db::connect("sqlite::memory:", 1).await.unwrap();
    let state = test_state(pool.clone()).with_ocr(uangku_api::ocr::OcrService::with_fixture(text));
    let app = uangku_api::app(state, ORIGIN);
    let token = register_token(&app, EMAIL, PASSWORD).await;
    Authed { app, pool, token }
}

pub async fn call(
    client: &Authed,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let sent = send(&client.app, method, uri, body, Some(&client.token)).await;
    (sent.status, sent.body)
}
