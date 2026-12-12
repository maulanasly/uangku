mod common;

use std::path::PathBuf;

use axum::http::{Method, StatusCode, header};
use common::{Authed, EMAIL, ORIGIN, PASSWORD, call, sibling};
use serde_json::{Value, json};
use tower::ServiceExt;
use uangku_api::{
    db,
    ocr::OcrService,
    scans::{self, ImageStore, ScanCapture},
};

const TRANSCRIPT: &str =
    "INDOMARET\nGULA PASIR 1KG 15.500\nTOTAL 15.500\nTUNAI 20.000\nKEMBALI 4.500";
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46];

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uangku-{label}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A client whose scans are captured into `dir` when its email is allow-listed.
async fn capturing_client(dir: &PathBuf, allowed: &[&str]) -> Authed {
    let pool = db::connect("sqlite::memory:", 1).await.unwrap();
    let state = common::test_state(pool.clone())
        .with_ocr(OcrService::with_fixture(TRANSCRIPT))
        .with_scan_capture(ScanCapture::new(dir, allowed.iter().copied()));
    let app = uangku_api::app(state, ORIGIN);
    let sent = common::send(
        &app,
        Method::POST,
        "/api/auth/register",
        Some(json!({ "email": EMAIL, "password": PASSWORD })),
        None,
    )
    .await;
    let token = sent
        .cookie
        .unwrap()
        .strip_prefix("uangku_session=")
        .unwrap()
        .to_string();
    Authed { app, pool, token }
}

async fn upload(client: &Authed) -> (StatusCode, Value) {
    upload_as(client, None).await
}

async fn upload_as(client: &Authed, purpose: Option<&str>) -> (StatusCode, Value) {
    let boundary = "uangku-test-boundary";
    let mut body = Vec::new();
    if let Some(purpose) = purpose {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"purpose\"\r\n\r\n{purpose}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        &format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"r.jpg\"\r\n\
         Content-Type: image/jpeg\r\n\r\n"
        )
        .into_bytes(),
    );
    body.extend_from_slice(JPEG);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = client
        .app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .method(Method::POST)
                .uri("/api/receipts/parse")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::AUTHORIZATION, format!("Bearer {}", client.token))
                .body(axum::body::Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn transaction(scan_id: Option<&str>, verified: bool) -> Value {
    json!({
        "date": "2026-12-08T10:00:00Z",
        "amount": 15500,
        "category": "cat_food",
        "merchant": "Indomaret Sudirman",
        "items": [{ "name": "Gula pasir 1kg", "total": 15500 }],
        "scanId": scan_id,
        "scanVerified": verified,
    })
}

#[tokio::test]
async fn captured_scan_becomes_a_verified_label_on_export() {
    let dir = temp_dir("scans");
    let client = capturing_client(&dir, &[EMAIL]).await;

    let (status, parsed) = upload(&client).await;
    assert_eq!(status, StatusCode::OK, "{parsed:?}");
    let scan_id = parsed["scanId"].as_str().expect("scan kept").to_string();

    let (status, saved) = call(
        &client,
        Method::POST,
        "/api/transactions",
        Some(transaction(Some(&scan_id), true)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{saved:?}");

    let out = temp_dir("export");
    let summary = scans::export(&client.pool, &ImageStore::new(&dir), &out)
        .await
        .unwrap();
    assert_eq!(summary.scans, 1);
    assert_eq!(summary.labelled, 1);
    assert_eq!(summary.verified, 1);
    assert_eq!(summary.missing_images, 0);

    let jsonl = std::fs::read_to_string(out.join("labels.jsonl")).unwrap();
    let record: Value = serde_json::from_str(jsonl.lines().next().unwrap()).unwrap();
    assert_eq!(record["id"], scan_id);
    assert_eq!(record["provider"], "fixture");
    assert_eq!(record["verified"], true);
    assert_eq!(record["draft"]["merchant"], "INDOMARET");
    // The label is what the user saved, not what the parser guessed.
    assert_eq!(record["label"]["merchant"], "Indomaret Sudirman");
    assert_eq!(record["label"]["items"][0]["name"], "Gula pasir 1kg");
    assert!(
        record["ocr"]["text"]
            .as_str()
            .unwrap()
            .contains("INDOMARET")
    );
    let image = out.join(record["image"].as_str().unwrap());
    assert_eq!(std::fs::read(image).unwrap(), JPEG);
}

#[tokio::test]
async fn unverified_and_unsaved_scans_export_without_a_verified_label() {
    let dir = temp_dir("scans");
    let client = capturing_client(&dir, &[EMAIL]).await;

    let (_, first) = upload(&client).await;
    let (_, _unsaved) = upload(&client).await;
    let (status, _) = call(
        &client,
        Method::POST,
        "/api/transactions",
        Some(transaction(first["scanId"].as_str(), false)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let summary = scans::export(&client.pool, &ImageStore::new(&dir), &temp_dir("export"))
        .await
        .unwrap();
    assert_eq!(summary.scans, 2);
    assert_eq!(summary.labelled, 1);
    assert_eq!(summary.verified, 0);
}

#[tokio::test]
async fn accounts_outside_the_allow_list_are_not_captured() {
    let dir = temp_dir("scans");
    let client = capturing_client(&dir, &["someone-else@example.com"]).await;

    let (status, parsed) = upload(&client).await;
    assert_eq!(status, StatusCode::OK);
    assert!(parsed["scanId"].is_null());
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM receipt_scans")
        .fetch_one(&client.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[tokio::test]
async fn a_stale_or_foreign_scan_id_does_not_block_saving() {
    let dir = temp_dir("scans");
    let owner = capturing_client(&dir, &[EMAIL]).await;
    let (_, parsed) = upload(&owner).await;
    let scan_id = parsed["scanId"].as_str().unwrap().to_string();

    // Another account cannot claim the owner's scan.
    let other = sibling(&owner, "other@example.com").await;
    let (status, _) = call(
        &other,
        Method::POST,
        "/api/transactions",
        Some(transaction(Some(&scan_id), true)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let linked: Option<String> =
        sqlx::query_scalar("SELECT transaction_id FROM receipt_scans WHERE id = ?")
            .bind(&scan_id)
            .fetch_one(&owner.pool)
            .await
            .unwrap();
    assert!(linked.is_none());

    let (status, _) = call(
        &owner,
        Method::POST,
        "/api/transactions",
        Some(transaction(Some("no-such-scan"), true)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
}

#[tokio::test]
async fn shopping_list_photos_are_parsed_but_not_kept() {
    let dir = temp_dir("scans");
    let client = capturing_client(&dir, &[EMAIL]).await;

    let (status, parsed) = upload_as(&client, Some("list")).await;
    assert_eq!(status, StatusCode::OK, "{parsed:?}");
    assert!(parsed["scanId"].is_null());
    assert_eq!(parsed["receipt"]["items"][0]["name"], "GULA PASIR 1KG");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM receipt_scans")
        .fetch_one(&client.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn scanning_a_saved_photo_again_points_at_its_transaction() {
    let dir = temp_dir("scans");
    let client = capturing_client(&dir, &[EMAIL]).await;
    let (_, first) = upload(&client).await;
    assert!(first["previousTransactionId"].is_null());
    let (_, saved) = call(
        &client,
        Method::POST,
        "/api/transactions",
        Some(transaction(first["scanId"].as_str(), false)),
    )
    .await;
    let (_, again) = upload(&client).await;
    assert_eq!(again["previousTransactionId"], saved["id"]);
    // Once that transaction is gone there is nothing to point at.
    let uri = format!("/api/transactions/{}", saved["id"].as_str().unwrap());
    call(&client, Method::DELETE, &uri, None).await;
    let (_, after) = upload(&client).await;
    assert!(after["previousTransactionId"].is_null());
}
