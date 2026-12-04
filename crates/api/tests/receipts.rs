mod common;

use axum::http::{Method, StatusCode, header};
use common::{client_with_ocr, send, test_app};
use uangku_api::ocr::MAX_IMAGE_BYTES;

const TRANSCRIPT: &str = "\
INDOMARET
JL. SUDIRMAN NO. 12
BANDUNG
STRUK : 000000015
10/08/2026 08:12:44
GULA PASIR 1KG 15.500
TEH SOSRO 500ML 2 x 5.000 10.000
SUBTOTAL 25.500
DISKON 5% -1.275
TOTAL 24.225
TUNAI 25.000
KEMBALI 775";

fn multipart(boundary: &str, bytes: &[u8], content_type: &str) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"image\"; filename=\"receipt.jpg\"\r\n\
             Content-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46];

async fn upload(client: &common::Authed, bytes: &[u8], content_type: &str) -> common::Sent {
    let boundary = "uangku-test-boundary";
    let request = axum::http::Request::builder()
        .method(Method::POST)
        .uri("/api/receipts/parse")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::AUTHORIZATION, format!("Bearer {}", client.token))
        .body(axum::body::Body::from(multipart(
            boundary,
            bytes,
            content_type,
        )))
        .unwrap();
    // Reuse the shared send() plumbing by issuing the prepared request through it.
    let _ = request;
    let body = multipart(boundary, bytes, content_type);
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
    let headers = response.headers().clone();
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let body = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
    };
    common::Sent {
        status,
        body,
        cookie: None,
        headers,
    }
}

use tower::ServiceExt;

#[tokio::test]
async fn parses_a_receipt_with_the_configured_provider() {
    let client = client_with_ocr(TRANSCRIPT).await;
    let sent = upload(&client, JPEG, "image/jpeg").await;

    assert_eq!(sent.status, StatusCode::OK, "{:?}", sent.body);
    assert_eq!(sent.body["provider"], "fixture");
    let receipt = &sent.body["receipt"];
    assert_eq!(receipt["merchant"], "INDOMARET");
    assert_eq!(receipt["amount"], 24_225.0);
    assert_eq!(receipt["subtotal"], 25_500.0);
    assert_eq!(receipt["totalDiscount"], 1_275.0);
    assert_eq!(receipt["changeDue"], 775.0);
    assert_eq!(receipt["items"].as_array().unwrap().len(), 2);
    assert_eq!(receipt["items"][1]["quantity"], 2.0);
    assert!(receipt["rawText"].as_str().unwrap().contains("INDOMARET"));
}

#[tokio::test]
async fn parsing_requires_a_session() {
    let client = test_app().await;
    let sent = send(&client.app, Method::POST, "/api/receipts/parse", None, None).await;
    assert_eq!(sent.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rejects_non_images_by_content_not_by_declared_type() {
    let client = client_with_ocr(TRANSCRIPT).await;

    let sent = upload(&client, b"%PDF-1.7 not an image", "image/jpeg").await;
    assert_eq!(sent.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(sent.body["error"]["code"], "unsupported_media_type");

    // A JPEG declares the wrong type but the bytes win.
    let sent = upload(&client, JPEG, "text/plain").await;
    assert_eq!(sent.status, StatusCode::OK);
}

#[tokio::test]
async fn rejects_missing_and_oversized_images() {
    let client = client_with_ocr(TRANSCRIPT).await;

    let boundary = "uangku-test-boundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nhello\r\n--{boundary}--\r\n"
    );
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
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let mut huge = JPEG.to_vec();
    huge.resize(MAX_IMAGE_BYTES + 1, 0);
    let sent = upload(&client, &huge, "image/jpeg").await;
    assert_eq!(sent.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        sent.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("larger than")
    );
}

#[tokio::test]
async fn enforces_the_per_account_quota() {
    let client = client_with_ocr(TRANSCRIPT).await;
    for attempt in 1..=30 {
        let sent = upload(&client, JPEG, "image/jpeg").await;
        assert_eq!(sent.status, StatusCode::OK, "attempt {attempt}");
    }
    let blocked = upload(&client, JPEG, "image/jpeg").await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(blocked.body["error"]["code"], "rate_limited");
    assert!(blocked.headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn reports_no_configured_provider_clearly() {
    let client = test_app().await;
    let sent = upload(&client, JPEG, "image/jpeg").await;
    assert_eq!(sent.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        sent.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no OCR provider")
    );
}
