//! Confirming an email address, resetting a password, and the CSRF token (ADR-0011).

mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{EMAIL, ORIGIN, PASSWORD, Sent, send, send_with_ip, test_app, test_state};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tower::ServiceExt;
use uangku_api::{
    AppState, db,
    mail::{Mail, Mailer},
};

const URL: &str = "https://uangku.example.com";
const NEW: &str = "a different long password";

struct Server {
    app: Router,
    pool: SqlitePool,
    outbox: Arc<Mutex<Vec<Mail>>>,
}

impl Server {
    async fn start() -> Self {
        Self::with(|_| {}).await
    }

    async fn with(change: impl FnOnce(&mut AppState)) -> Self {
        let pool = db::connect("sqlite::memory:", 1).await.unwrap();
        let (mailer, outbox) = Mailer::memory(URL);
        let mut state = test_state(pool.clone()).with_mail(mailer);
        change(&mut state);
        Self {
            app: uangku_api::app(state, ORIGIN),
            pool,
            outbox,
        }
    }

    async fn post(&self, path: &str, body: Value, bearer: Option<&str>) -> Sent {
        let uri = format!("/api/auth/{path}");
        send(&self.app, Method::POST, &uri, Some(body), bearer).await
    }

    async fn register(&self, email: &str) -> String {
        let body = json!({ "email": email, "password": PASSWORD });
        let sent = self.post("register", body, None).await;
        assert_eq!(sent.status, StatusCode::CREATED, "{:?}", sent.body);
        assert_eq!(sent.body["needsVerification"], true);
        session(&sent)
    }

    /// The `n`th message, once it is sent: that happens after the answer.
    async fn mail(&self, n: usize) -> Mail {
        for _ in 0..200 {
            if let Some(mail) = self.outbox.lock().unwrap().get(n) {
                return mail.clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("message {n} was never sent");
    }

    /// How many messages were sent, after any still on the way.
    async fn settled(&self) -> usize {
        tokio::time::sleep(Duration::from_millis(150)).await;
        self.outbox.lock().unwrap().len()
    }

    async fn verify(&self, token: &str, bearer: &str) -> StatusCode {
        let body = json!({ "token": token });
        self.post("verify", body, Some(bearer)).await.status
    }

    async fn reset(&self, token: &str, password: &str) -> Sent {
        let body = json!({ "token": token, "password": password });
        self.post("password/reset", body, None).await
    }

    async fn forgot(&self, email: &str, ip: &str) -> StatusCode {
        let body = Some(json!({ "email": email }));
        let uri = "/api/auth/password/forgot";
        send_with_ip(&self.app, Method::POST, uri, body, None, Some(ip))
            .await
            .status
    }

    async fn login(&self, password: &str) -> StatusCode {
        let body = json!({ "email": EMAIL, "password": password });
        self.post("login", body, None).await.status
    }

    async fn reaches_records(&self, bearer: &str) -> StatusCode {
        let uri = "/api/transactions";
        send(&self.app, Method::GET, uri, None, Some(bearer))
            .await
            .status
    }
}

fn session(sent: &Sent) -> String {
    let cookie = sent.cookie.as_deref().expect("a session");
    cookie.strip_prefix("uangku_session=").unwrap().to_string()
}

fn token_in(mail: &Mail, page: &str) -> String {
    let start = format!("{URL}/{page}#");
    let rest = mail.body.split_once(&start).expect("a link").1;
    rest.lines().next().unwrap().to_string()
}

#[tokio::test]
async fn an_account_reaches_nothing_until_its_email_is_confirmed() {
    let server = Server::start().await;
    let token = server.register(EMAIL).await;

    for uri in [
        "/api/transactions",
        "/api/categories",
        "/api/spaces",
        "/api/shopping-lists",
        "/api/prices",
    ] {
        let sent = send(&server.app, Method::GET, uri, None, Some(&token)).await;
        assert_eq!(sent.status, StatusCode::FORBIDDEN, "{uri}");
        assert_eq!(sent.body["error"]["code"], "email_unverified", "{uri}");
    }
    let me = send(&server.app, Method::GET, "/api/auth/me", None, Some(&token)).await;
    assert_eq!(me.body["needsVerification"], true);

    let mail = server.mail(0).await;
    assert_eq!(mail.to, EMAIL);
    let link = token_in(&mail, "verify");
    let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM email_tokens")
        .fetch_all(&server.pool)
        .await
        .unwrap();
    assert!(!stored.contains(&link), "only a hash is kept");

    assert_eq!(
        server.verify("nonsense", &token).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.verify(&link, &token).await, StatusCode::OK);
    assert_eq!(server.reaches_records(&token).await, StatusCode::OK);
}

#[tokio::test]
async fn opening_a_strangers_confirmation_link_confirms_nothing_for_them() {
    let server = Server::start().await;
    // A stranger signs up with my address; I am signed in as someone else, or nobody.
    let stranger = server.register(EMAIL).await;
    let link = token_in(&server.mail(0).await, "verify");
    let mine = server.register("mine@example.com").await;
    assert_eq!(server.verify(&link, &mine).await, StatusCode::NOT_FOUND);
    let anonymous = server.post("verify", json!({ "token": link }), None).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        server.reaches_records(&stranger).await,
        StatusCode::FORBIDDEN
    );

    // I can take the account over by reset, which ends the stranger's session.
    assert_eq!(server.forgot(EMAIL, "1.1.1.1").await, StatusCode::ACCEPTED);
    let reset = token_in(&server.mail(2).await, "reset");
    let sent = server.reset(&reset, NEW).await;
    assert_eq!(sent.status, StatusCode::OK);
    assert_eq!(sent.body["needsVerification"], false);
    assert_eq!(
        server.reaches_records(&stranger).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server.reaches_records(&session(&sent)).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn confirmation_links_expire() {
    let server = Server::start().await;
    let token = server.register(EMAIL).await;
    let link = token_in(&server.mail(0).await, "verify");
    sqlx::query("UPDATE email_tokens SET expires_at = '2020-01-01T00:00:00+00:00'")
        .execute(&server.pool)
        .await
        .unwrap();
    assert_eq!(server.verify(&link, &token).await, StatusCode::NOT_FOUND);

    let sent = server.post("verify/resend", json!({}), Some(&token)).await;
    assert_eq!(sent.status, StatusCode::NO_CONTENT);
    let fresh = token_in(&server.mail(1).await, "verify");
    assert_eq!(server.verify(&fresh, &token).await, StatusCode::OK);
    // Nothing more to send, and opening the link again is not an error.
    server.post("verify/resend", json!({}), Some(&token)).await;
    assert_eq!(server.settled().await, 2);
    assert_eq!(server.verify(&fresh, &token).await, StatusCode::OK);
}

#[tokio::test]
async fn a_mistyped_address_can_be_corrected_until_one_is_confirmed() {
    let server = Server::start().await;
    let token = server.register("tpyo@example.com").await;
    let old = token_in(&server.mail(0).await, "verify");
    server.register("taken@example.com").await;
    server.mail(1).await;

    let change = |email: &str| {
        let body = json!({ "email": email });
        server.post("verify/email", body, Some(&token))
    };
    assert_eq!(
        change("Taken@example.com").await.status,
        StatusCode::CONFLICT
    );
    let sent = change(EMAIL).await;
    assert_eq!(sent.status, StatusCode::OK, "{:?}", sent.body);
    assert_eq!(sent.body["email"], EMAIL);

    let mail = server.mail(2).await;
    assert_eq!(mail.to, EMAIL);
    // Whoever owns the mistyped address cannot confirm, or reset, the new one.
    assert_eq!(server.verify(&old, &token).await, StatusCode::NOT_FOUND);
    let link = token_in(&mail, "verify");
    assert_eq!(server.verify(&link, &token).await, StatusCode::OK);
    assert_eq!(
        change("other@example.com").await.status,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn a_forgotten_password_is_replaced_by_email_once() {
    let server = Server::start().await;
    let old_session = server.register(EMAIL).await;
    server.mail(0).await;
    assert_eq!(
        server.forgot(" User@Example.com ", "1.1.1.1").await,
        StatusCode::ACCEPTED
    );
    assert_eq!(server.forgot(EMAIL, "1.1.1.1").await, StatusCode::ACCEPTED);
    let first = token_in(&server.mail(1).await, "reset");
    let second = token_in(&server.mail(2).await, "reset");

    // A refused password leaves the link usable.
    let weak = server.reset(&first, "short").await;
    assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(server.login(NEW).await, StatusCode::UNAUTHORIZED);

    let sent = server.reset(&first, NEW).await;
    assert_eq!(sent.status, StatusCode::OK, "{:?}", sent.body);
    assert!(sent.body["csrfToken"].is_string());
    assert_eq!(
        server.reaches_records(&old_session).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(server.login(PASSWORD).await, StatusCode::UNAUTHORIZED);
    assert_eq!(server.login(NEW).await, StatusCode::OK);
    assert!(server.mail(3).await.subject.contains("was changed"));

    for used in [&first, &second] {
        assert_eq!(
            server.reset(used, PASSWORD).await.status,
            StatusCode::NOT_FOUND
        );
    }
}

#[tokio::test]
async fn the_two_kinds_of_link_are_not_interchangeable_and_resets_expire() {
    let server = Server::start().await;
    let token = server.register(EMAIL).await;
    let verify = token_in(&server.mail(0).await, "verify");
    server.forgot(EMAIL, "1.1.1.1").await;
    let reset = token_in(&server.mail(1).await, "reset");
    assert_eq!(
        server.reset(&verify, NEW).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.verify(&reset, &token).await, StatusCode::NOT_FOUND);

    sqlx::query("UPDATE email_tokens SET expires_at = '2020-01-01T00:00:00+00:00'")
        .execute(&server.pool)
        .await
        .unwrap();
    assert_eq!(
        server.reset(&reset, NEW).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn asking_for_a_reset_reveals_nothing_and_floods_nobody() {
    let server = Server::start().await;
    server.register(EMAIL).await;
    server.mail(0).await;
    assert_eq!(
        server.forgot("nobody@example.com", "9.9.9.9").await,
        StatusCode::ACCEPTED
    );
    assert_eq!(server.settled().await, 1, "nobody to write to");

    // One visitor is told to wait; many visitors still send one person only so much.
    for _ in 0..4 {
        server.forgot("nobody@example.com", "9.9.9.9").await;
    }
    assert_eq!(
        server.forgot(EMAIL, "9.9.9.9").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    for n in 0..8 {
        assert_eq!(
            server.forgot(EMAIL, &format!("2.2.2.{n}")).await,
            StatusCode::ACCEPTED
        );
    }
    assert_eq!(server.settled().await, 1 + 5);
}

#[tokio::test]
async fn links_ignore_the_host_a_request_claims() {
    let server = Server::start().await;
    server.register(EMAIL).await;
    server.mail(0).await;
    let request = Request::post("/api/auth/password/forgot")
        .header(header::HOST, "evil.example.net")
        .header("x-forwarded-host", "evil.example.net")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "email": EMAIL }).to_string()))
        .unwrap();
    server.app.clone().oneshot(request).await.unwrap();
    let mail = server.mail(1).await;
    assert!(mail.body.contains(URL) && !mail.body.contains("evil"));
}

#[tokio::test]
async fn an_invited_person_confirms_their_email_too() {
    let server = Server::with(|state| state.open_registration = false).await;
    let mut tx = server.pool.begin().await.unwrap();
    let owner = uangku_api::auth::create_user(&mut tx, "owner@example.com", PASSWORD, "Rp")
        .await
        .unwrap();
    uangku_api::auth::mark_verified(&mut tx, &owner)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let login = json!({ "email": "owner@example.com", "password": PASSWORD });
    let owner = session(&server.post("login", login, None).await);
    let as_owner = |uri: String, body: Value| {
        let (app, owner) = (server.app.clone(), owner.clone());
        async move {
            send(&app, Method::POST, &uri, Some(body), Some(&owner))
                .await
                .body
        }
    };
    let group = json!({ "name": "Family", "currency": "Rp" });
    let group = as_owner("/api/spaces".into(), group).await;
    let uri = format!("/api/spaces/{}/invites", group["id"].as_str().unwrap());
    let invite = as_owner(uri, json!({})).await["token"].clone();

    let body = json!({ "email": EMAIL, "password": PASSWORD, "invite": invite });
    let budi = session(&server.post("register", body, None).await);
    let uri = "/api/invites/accept";
    let accept = json!({ "token": invite });
    let early = send(
        &server.app,
        Method::POST,
        uri,
        Some(accept.clone()),
        Some(&budi),
    )
    .await;
    assert_eq!(early.status, StatusCode::FORBIDDEN);
    server
        .verify(&token_in(&server.mail(0).await, "verify"), &budi)
        .await;
    let joined = send(&server.app, Method::POST, uri, Some(accept), Some(&budi)).await;
    assert_eq!(joined.status, StatusCode::OK, "{:?}", joined.body);
}

#[tokio::test]
async fn a_server_without_email_asks_for_no_confirmation_and_says_so() {
    let client = test_app().await;
    let me = send(
        &client.app,
        Method::GET,
        "/api/auth/me",
        None,
        Some(&client.token),
    )
    .await;
    assert_eq!(me.body["needsVerification"], false);
    let config = send(&client.app, Method::GET, "/api/auth/config", None, None).await;
    assert_eq!(config.body["sendsEmail"], false);
    let body = Some(json!({ "email": EMAIL }));
    let uri = "/api/auth/password/forgot";
    let sent = send(&client.app, Method::POST, uri, body, None).await;
    assert_eq!(sent.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn accounts_from_before_confirmation_keep_working() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version < 9) {
        sqlx::raw_sql(migration.sql.clone())
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO users (id, email, password_hash, created_at) VALUES ('a', 'a@b.c', 'x', '2026-01-01')")
        .execute(&pool)
        .await
        .unwrap();
    let last = migrator.iter().find(|m| m.version == 9).unwrap();
    sqlx::raw_sql(last.sql.clone())
        .execute(&pool)
        .await
        .unwrap();
    let verified: String = sqlx::query_scalar("SELECT email_verified_at FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(verified, "2026-01-01");
}

async fn with_cookie(
    app: &Router,
    method: Method,
    uri: &str,
    session: &str,
    csrf: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, format!("uangku_session={session}"));
    if let Some(csrf) = csrf {
        request = request.header("x-csrf-token", csrf);
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/json");
            Body::from(body.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn changes_made_with_the_cookie_need_the_sessions_csrf_token() {
    let alice = test_app().await;
    let bob = common::sibling(&alice, "bob@example.com").await;
    let me = |client: &common::Authed| {
        let (app, token) = (client.app.clone(), client.token.clone());
        async move {
            let (status, me) =
                with_cookie(&app, Method::GET, "/api/auth/me", &token, None, None).await;
            assert_eq!(status, StatusCode::OK, "reading needs none");
            me["csrfToken"].as_str().unwrap().to_string()
        }
    };
    let (mine, bobs) = (me(&alice).await, me(&bob).await);
    assert_ne!(
        mine, alice.token,
        "the session itself is never exposed to scripts"
    );

    let writes = [
        (Method::POST, "/api/transactions"),
        (Method::PATCH, "/api/transactions/x"),
        (Method::DELETE, "/api/transactions/x"),
        (Method::POST, "/api/receipts/parse"),
        (Method::POST, "/api/categories"),
        (Method::PATCH, "/api/categories/cat_food"),
        (Method::DELETE, "/api/categories/cat_food"),
        (Method::PUT, "/api/budgets/cat_food"),
        (Method::POST, "/api/shopping-lists"),
        (Method::POST, "/api/spaces"),
        (Method::DELETE, "/api/spaces/x"),
        (Method::POST, "/api/invites/accept"),
        (Method::PATCH, "/api/auth/me"),
        (Method::POST, "/api/auth/logout"),
        (Method::POST, "/api/auth/verify"),
        (Method::POST, "/api/auth/verify/resend"),
        (Method::POST, "/api/auth/verify/email"),
    ];
    for (method, uri) in writes {
        for wrong in [None, Some(""), Some("nonsense"), Some(bobs.as_str())] {
            let body = Some(json!({}));
            let (status, answer) =
                with_cookie(&alice.app, method.clone(), uri, &alice.token, wrong, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri} {wrong:?}");
            assert_eq!(answer["error"]["code"], "csrf", "{method} {uri} {wrong:?}");
        }
    }

    let body = Some(json!({ "theme": "dark" }));
    let uri = "/api/auth/me";
    let (status, _) = with_cookie(
        &alice.app,
        Method::PATCH,
        uri,
        &alice.token,
        Some(&mine),
        body,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let uri = "/api/auth/logout";
    let (status, _) = with_cookie(&alice.app, Method::POST, uri, &alice.token, None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "nobody else can sign me out");
    let (status, _) = with_cookie(
        &alice.app,
        Method::POST,
        uri,
        &alice.token,
        Some(&mine),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // A leftover cookie gets in nobody's way.
    let (status, _) = with_cookie(&alice.app, Method::POST, uri, &alice.token, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let body = Some(json!({ "email": EMAIL, "password": PASSWORD }));
    let uri = "/api/auth/login";
    let (status, answer) =
        with_cookie(&alice.app, Method::POST, uri, &alice.token, None, body).await;
    assert_eq!(status, StatusCode::OK);
    assert!(answer["csrfToken"].is_string());
}
