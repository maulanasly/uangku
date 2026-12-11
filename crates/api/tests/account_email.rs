//! Signing up by email, resetting a password, changing address, and the CSRF token (ADR-0011).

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

    async fn sign_up(&self, email: &str, ip: &str, invite: Option<&str>) -> Sent {
        let body = Some(json!({ "email": email, "invite": invite }));
        let uri = "/api/auth/signup";
        send_with_ip(&self.app, Method::POST, uri, body, None, Some(ip)).await
    }

    async fn finish(&self, token: &str, password: &str) -> Sent {
        let body = json!({ "token": token, "password": password, "currency": "Rp" });
        self.post("signup/finish", body, None).await
    }

    /// Signs up all the way; the link is the next message sent.
    async fn register(&self, email: &str) -> String {
        let n = self.settled().await;
        // Each from a different address, so only tests about limits meet them.
        let ip = format!("10.0.0.{n}");
        assert_eq!(
            self.sign_up(email, &ip, None).await.status,
            StatusCode::ACCEPTED
        );
        let link = token_in(&self.mail(n).await, "welcome");
        let sent = self.finish(&link, PASSWORD).await;
        assert_eq!(sent.status, StatusCode::CREATED, "{:?}", sent.body);
        assert_eq!(sent.body["email"], email);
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

    async fn change(&self, email: &str, password: &str, bearer: &str) -> StatusCode {
        let body = json!({ "email": email, "password": password });
        self.post("email", body, Some(bearer)).await.status
    }

    async fn confirm(&self, token: &str, bearer: &str) -> Sent {
        let body = json!({ "token": token });
        self.post("email/confirm", body, Some(bearer)).await
    }

    async fn accounts(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await
            .unwrap()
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
async fn an_account_exists_only_once_its_address_is_proven() {
    let server = Server::start().await;
    let sent = server.sign_up(" User@Example.com ", "1.1.1.1", None).await;
    assert_eq!(sent.status, StatusCode::ACCEPTED);
    assert!(sent.cookie.is_none());
    assert_eq!(server.accounts().await, 0);
    let one_step = json!({ "email": EMAIL, "password": PASSWORD });
    let one_step = server.post("register", one_step, None).await;
    assert_eq!(one_step.status, StatusCode::FORBIDDEN, "no way around it");

    let mail = server.mail(0).await;
    assert_eq!(mail.to, EMAIL);
    let link = token_in(&mail, "welcome");
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM signups")
        .fetch_one(&server.pool)
        .await
        .unwrap();
    assert_ne!(stored, link, "only a hash is kept");

    assert_eq!(
        server.finish("nonsense", PASSWORD).await.status,
        StatusCode::NOT_FOUND
    );
    // A refused password leaves the link usable.
    let weak = server.finish(&link, "short").await;
    assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    let sent = server.finish(&link, PASSWORD).await;
    assert_eq!(sent.status, StatusCode::CREATED);
    assert_eq!(
        server.reaches_records(&session(&sent)).await,
        StatusCode::OK
    );
    assert_eq!(
        server.finish(&link, NEW).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.login(PASSWORD).await, StatusCode::OK);
}

#[tokio::test]
async fn signing_up_never_reveals_who_has_an_account() {
    let server = Server::start().await;
    server.register(EMAIL).await;
    let known = server.sign_up(EMAIL, "1.1.1.1", None).await;
    let new = server.sign_up("new@example.com", "1.1.1.1", None).await;
    assert_eq!((known.status, &known.body), (new.status, &new.body));
    let mut names: Vec<_> = known
        .headers
        .keys()
        .map(|k| k.as_str().to_string())
        .collect();
    let mut others: Vec<_> = new.headers.keys().map(|k| k.as_str().to_string()).collect();
    names.sort();
    others.sort();
    assert_eq!(names, others);

    // Only the owner of the address learns it, by email.
    let sent = [server.mail(1).await, server.mail(2).await];
    let told = sent.iter().find(|m| m.to == EMAIL).unwrap();
    assert!(told.subject.contains("already"));
    assert!(!told.body.contains("welcome#"));
    assert_eq!(server.accounts().await, 1);
    // Nor does signing in afterwards tell the two apart.
    for email in [EMAIL, "new@example.com"] {
        let body = json!({ "email": email, "password": NEW });
        let sent = server.post("login", body, None).await;
        assert_eq!(sent.status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn sign_ups_flood_nobody() {
    let server = Server::start().await;
    for n in 0..8 {
        let sent = server.sign_up(EMAIL, &format!("2.2.2.{n}"), None).await;
        assert_eq!(sent.status, StatusCode::ACCEPTED);
    }
    assert_eq!(server.settled().await, 5, "one address gets only so much");
    for n in 0..5 {
        server
            .sign_up(&format!("{n}@example.com"), "9.9.9.9", None)
            .await;
    }
    let sent = server.sign_up("x@example.com", "9.9.9.9", None).await;
    assert_eq!(sent.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn unfinished_sign_ups_expire_and_are_removed() {
    let server = Server::start().await;
    let token = server.register("kept@example.com").await;
    server.sign_up(EMAIL, "1.1.1.1", None).await;
    let link = token_in(&server.mail(1).await, "welcome");
    server.forgot("kept@example.com", "1.1.1.1").await;
    server.mail(2).await;
    let auth = |pool: SqlitePool| async move { uangku_api::auth::remove_expired(&pool).await };
    assert_eq!(
        auth(server.pool.clone()).await.unwrap(),
        0,
        "nothing is due yet"
    );

    for table in ["signups", "email_tokens"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET expires_at = '2020-01-01T00:00:00+00:00'"
        )))
        .execute(&server.pool)
        .await
        .unwrap();
    }
    assert_eq!(
        server.finish(&link, PASSWORD).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(auth(server.pool.clone()).await.unwrap(), 2);
    // The account and its session stay.
    assert_eq!(server.reaches_records(&token).await, StatusCode::OK);
}

#[tokio::test]
async fn an_address_changes_once_the_new_one_is_confirmed() {
    let server = Server::start().await;
    let token = server.register(EMAIL).await;
    let new = "new@example.com";
    assert_eq!(
        server.change(new, "not the password", &token).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        server.change(EMAIL, PASSWORD, &token).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        server.change(new, PASSWORD, &token).await,
        StatusCode::ACCEPTED
    );

    let warning = server.mail(1).await;
    assert_eq!(warning.to, EMAIL);
    assert!(warning.subject.contains("about to change"));
    let mail = server.mail(2).await;
    assert_eq!(mail.to, new);
    assert_eq!(
        server.login(PASSWORD).await,
        StatusCode::OK,
        "nothing changed yet"
    );
    // A reset link sent to the old address must not outlive the change.
    server.forgot(EMAIL, "1.1.1.1").await;
    let reset = token_in(&server.mail(3).await, "reset");

    let link = token_in(&mail, "email");
    let sent = server.confirm(&link, &token).await;
    assert_eq!(
        (sent.status, &sent.body["email"]),
        (StatusCode::OK, &json!(new))
    );
    assert_eq!(server.mail(4).await.to, EMAIL);
    assert_eq!(
        server.login(PASSWORD).await,
        StatusCode::UNAUTHORIZED,
        "old address"
    );
    let body = json!({ "email": new, "password": PASSWORD });
    assert_eq!(
        server.post("login", body, None).await.status,
        StatusCode::OK
    );
    assert_eq!(
        server.reset(&reset, NEW).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        server.confirm(&link, &token).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn only_the_account_that_asked_can_change_its_address() {
    let server = Server::start().await;
    let stranger = server.register("stranger@example.com").await;
    let mine = server.register(EMAIL).await;
    // A stranger points their account at an address; its owner opens the link.
    server
        .change("me@work.example.com", PASSWORD, &stranger)
        .await;
    let link = token_in(&server.mail(3).await, "email");
    assert_eq!(
        server.confirm(&link, &mine).await.status,
        StatusCode::NOT_FOUND
    );
    let anonymous = server
        .post("email/confirm", json!({ "token": link }), None)
        .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    // Nor is it a way to reset a password, and one sign-up cannot pass for another link.
    assert_eq!(server.reset(&link, NEW).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        server.finish(&link, NEW).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn changing_to_a_taken_address_reveals_nothing_and_takes_nothing() {
    let server = Server::start().await;
    let token = server.register(EMAIL).await;
    server.register("taken@example.com").await;
    assert_eq!(
        server.change("Taken@example.com", PASSWORD, &token).await,
        StatusCode::ACCEPTED
    );
    let mail = server.mail(3).await;
    assert_eq!(mail.to, "taken@example.com");
    assert!(mail.subject.contains("already") && !mail.body.contains("email#"));

    // Taken between asking and confirming.
    server.change("late@example.com", PASSWORD, &token).await;
    let link = token_in(&server.mail(5).await, "email");
    server.register("late@example.com").await;
    assert_eq!(
        server.confirm(&link, &token).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(server.login(PASSWORD).await, StatusCode::OK);
}

#[tokio::test]
async fn resetting_the_password_cancels_an_address_change() {
    let server = Server::start().await;
    let thief = server.register(EMAIL).await;
    server.change("thief@example.com", PASSWORD, &thief).await;
    let link = token_in(&server.mail(2).await, "email");
    server.forgot(EMAIL, "1.1.1.1").await;
    let reset = token_in(&server.mail(3).await, "reset");
    let owner = session(&server.reset(&reset, NEW).await);
    assert_eq!(
        server.confirm(&link, &thief).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server.confirm(&link, &owner).await.status,
        StatusCode::NOT_FOUND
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
async fn reset_links_expire() {
    let server = Server::start().await;
    server.register(EMAIL).await;
    server.forgot(EMAIL, "1.1.1.1").await;
    let reset = token_in(&server.mail(1).await, "reset");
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
async fn invited_people_sign_up_by_email_one_per_invite() {
    let server = Server::with(|state| state.open_registration = false).await;
    let mut tx = server.pool.begin().await.unwrap();
    uangku_api::auth::create_user(&mut tx, "owner@example.com", PASSWORD, "Rp")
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
    let invite = invite.as_str().unwrap();

    // Without one, a known and an unknown address are refused alike.
    for email in ["owner@example.com", EMAIL] {
        for bad in [None, Some("nonsense")] {
            let sent = server.sign_up(email, "3.3.3.3", bad).await;
            assert_eq!(sent.status, StatusCode::FORBIDDEN);
        }
    }
    // A mistyped address does not use the invite up.
    server
        .sign_up("tpyo@example.com", "1.1.1.1", Some(invite))
        .await;
    let typo = token_in(&server.mail(0).await, "welcome");
    server.sign_up(EMAIL, "1.1.1.1", Some(invite)).await;
    let link = token_in(&server.mail(1).await, "welcome");
    let budi = session(&server.finish(&link, PASSWORD).await);
    assert_eq!(
        server.finish(&typo, PASSWORD).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(server.accounts().await, 2);

    let body = Some(json!({ "token": invite }));
    let uri = "/api/invites/accept";
    let joined = send(&server.app, Method::POST, uri, body, Some(&budi)).await;
    assert_eq!(joined.status, StatusCode::OK, "{:?}", joined.body);
}

#[tokio::test]
async fn a_server_without_email_says_so() {
    let client = test_app().await;
    let config = send(&client.app, Method::GET, "/api/auth/config", None, None).await;
    assert_eq!(config.body["sendsEmail"], false);
    let body = Some(json!({ "email": EMAIL }));
    let uri = "/api/auth/password/forgot";
    let sent = send(&client.app, Method::POST, uri, body, None).await;
    assert_eq!(sent.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn existing_accounts_survive_the_migrations() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let migrator = sqlx::migrate!("./migrations");
    let account = "INSERT INTO users (id, email, password_hash, created_at) \
                   VALUES ('a', 'a@b.c', 'x', '2026-01-01')";
    for migration in migrator.iter() {
        if migration.version == 9 {
            sqlx::query(account).execute(&pool).await.unwrap();
        }
        sqlx::raw_sql(migration.sql.clone())
            .execute(&pool)
            .await
            .unwrap();
    }
    let email: String = sqlx::query_scalar("SELECT email FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(email, "a@b.c");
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
        (Method::POST, "/api/auth/email"),
        (Method::POST, "/api/auth/email/confirm"),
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
