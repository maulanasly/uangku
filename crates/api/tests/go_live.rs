//! What a public server needs: closed sign-ups, recovery, headers, whole backups.

mod common;

use axum::http::{Method, StatusCode};
use common::{Authed, ORIGIN, PASSWORD, call, send, test_app, test_state};
use serde_json::{Value, json};
use uangku_api::{auth, backup};

/// The same database behind a server that only takes invited sign-ups.
fn closed(client: &Authed) -> axum::Router {
    let mut state = test_state(client.pool.clone());
    state.open_registration = false;
    uangku_api::app(state, ORIGIN)
}

async fn sign_up(app: &axum::Router, email: &str, invite: Option<&str>) -> (StatusCode, Value) {
    let mut body = json!({ "email": email, "password": PASSWORD, "currency": "Rp" });
    if let Some(token) = invite {
        body["invite"] = json!(token);
    }
    let sent = send(app, Method::POST, "/api/auth/register", Some(body), None).await;
    let mut answer = sent.body;
    answer["token"] = json!(sent.cookie.map(|c| c.replace("uangku_session=", "")));
    (sent.status, answer)
}

async fn invite(owner: &Authed) -> String {
    let (_, group) = call(
        owner,
        Method::POST,
        "/api/spaces",
        Some(json!({ "name": "Family", "currency": "Rp" })),
    )
    .await;
    let uri = format!("/api/spaces/{}/invites", group["id"].as_str().unwrap());
    let (_, made) = call(owner, Method::POST, &uri, None).await;
    made["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn closed_sign_ups_take_one_account_per_invite() {
    let owner = test_app().await;
    let app = closed(&owner);
    let config = send(&app, Method::GET, "/api/auth/config", None, None).await;
    assert_eq!(config.body["openRegistration"], false);

    for bad in [None, Some("nonsense"), Some("")] {
        let (status, body) = sign_up(&app, "stranger@example.com", bad).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{bad:?} {body:?}");
    }
    // A taken email gets the same refusal, so a closed server reveals no accounts.
    assert_eq!(
        sign_up(&app, common::EMAIL, None).await.0,
        StatusCode::FORBIDDEN
    );

    let token = invite(&owner).await;
    // A refused password must not use the invite up.
    let weak = send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": "budi@example.com", "password": "short", "invite": token })),
        None,
    )
    .await;
    assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, budi) = sign_up(&app, "budi@example.com", Some(&token)).await;
    assert_eq!(status, StatusCode::CREATED, "{budi:?}");
    assert_eq!(
        sign_up(&app, "second@example.com", Some(&token)).await.0,
        StatusCode::FORBIDDEN
    );

    // The link is held for Budi: nobody else with an account can take the place.
    let accept = |bearer: String| {
        let (app, token) = (app.clone(), token.clone());
        async move {
            send(
                &app,
                Method::POST,
                "/api/invites/accept",
                Some(json!({ "token": token })),
                Some(&bearer),
            )
            .await
            .status
        }
    };
    let other = common::sibling(&owner, "other@example.com").await;
    assert_eq!(accept(other.token).await, StatusCode::NOT_FOUND);
    assert_eq!(
        accept(budi["token"].as_str().unwrap().to_string()).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_reset_password_replaces_the_old_one_and_ends_sessions() {
    let client = test_app().await;
    let new = "a different long password";
    auth::set_password(&client.pool, " User@Example.com ", new)
        .await
        .unwrap();
    let (status, _) = call(&client, Method::GET, "/api/auth/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "old sessions end");
    let login = |password: &'static str| {
        let app = client.app.clone();
        async move {
            send(
                &app,
                Method::POST,
                "/api/auth/login",
                Some(json!({ "email": common::EMAIL, "password": password })),
                None,
            )
            .await
            .status
        }
    };
    assert_eq!(login(PASSWORD).await, StatusCode::UNAUTHORIZED);
    assert_eq!(login(new).await, StatusCode::OK);
    assert!(
        auth::set_password(&client.pool, common::EMAIL, "short")
            .await
            .is_err()
    );
    assert!(
        auth::set_password(&client.pool, "nobody@example.com", new)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn responses_carry_security_headers() {
    let client = test_app().await;
    let sent = send(
        &client.app,
        Method::GET,
        "/api/transactions",
        None,
        Some(&client.token),
    )
    .await;
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "same-origin"),
        ("cache-control", "no-store"),
        ("strict-transport-security", "max-age=31536000"),
    ] {
        assert_eq!(sent.headers[name], value, "{name}");
    }
    let mut plain = test_state(client.pool.clone());
    plain.secure_cookies = false;
    let sent = send(
        &uangku_api::app(plain, ORIGIN),
        Method::GET,
        "/health",
        None,
        None,
    )
    .await;
    assert!(!sent.headers.contains_key("strict-transport-security"));
}

#[tokio::test]
async fn a_backup_includes_photos_and_can_be_checked() {
    let dir = std::env::temp_dir().join(format!("uangku-golive-{}", uuid::Uuid::new_v4()));
    let (photos, out) = (dir.join("photos"), dir.join("out"));
    std::fs::create_dir_all(photos.join("u/2026-12")).unwrap();
    std::fs::write(photos.join("u/2026-12/a.jpg"), b"photo").unwrap();
    std::fs::write(photos.join("u/2026-12/.half.tmp"), b"x").unwrap();
    let url = format!("sqlite://{}/live.sqlite", dir.display());
    let pool = uangku_api::db::connect(&url, 1).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    let id = auth::create_user(&mut tx, "me@example.com", PASSWORD, "Rp")
        .await
        .unwrap();
    tx.commit().await.unwrap();
    for key in ["u/2026-12/a.jpg", "u/2026-12/lost.jpg"] {
        sqlx::query("INSERT INTO receipt_scans (user_id, id, created_at, image_key, image_mime, image_sha256, provider, parsed_json) VALUES (?1, ?2, 'd', ?2, 'm', 'h', 'local', '{}')")
            .bind(&id)
            .bind(key)
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;

    let snapshot = backup::create(&url, &out, 7).await.unwrap();
    assert_eq!(backup::copy_photos(&photos, &out).unwrap(), 1);
    assert_eq!(
        backup::copy_photos(&photos, &out).unwrap(),
        0,
        "only new ones"
    );
    // A photo deleted from the server stays in the backup.
    std::fs::remove_file(photos.join("u/2026-12/a.jpg")).unwrap();
    backup::copy_photos(&photos, &out).unwrap();
    let checked = backup::verify(&snapshot).await.unwrap();
    assert_eq!(
        (
            checked.accounts,
            checked.transactions,
            checked.missing_photos
        ),
        (1, 0, 1)
    );

    let mut bytes = std::fs::read(&snapshot).unwrap();
    // Whole pages: part of one may be unused space, where damage is harmless.
    let middle = bytes.len() / 2 / 4096 * 4096;
    bytes[middle..middle + 2 * 4096].fill(0xAA);
    std::fs::write(&snapshot, bytes).unwrap();
    assert!(
        backup::verify(&snapshot).await.is_err(),
        "damage is noticed"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
