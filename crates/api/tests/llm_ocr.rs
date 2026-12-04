use std::sync::{Arc, Mutex};

use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use uangku_api::ocr::{LlmOcr, OcrService};

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Value>>>);

async fn completions(State(seen): State<Seen>, Json(body): Json<Value>) -> Json<Value> {
    seen.0.lock().unwrap().push(body);
    Json(json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "{\"merchant\":\"Indomaret\",\"date\":\"2026-08-10T08:12:44\",\"amount\":24225,\"items\":[{\"name\":\"GULA PASIR\",\"quantity\":1,\"total\":15500}],\"payment_method\":\"Cash\"}"
            }
        }]
    }))
}

async fn stub_llm() -> (String, Seen) {
    let seen = Seen::default();
    let app = Router::new()
        .route("/v1/chat/completions", post(completions))
        .with_state(seen.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}/v1"), seen)
}

#[tokio::test]
async fn llm_requests_are_openai_compatible_and_parsed() {
    let (base, seen) = stub_llm().await;
    let service = OcrService::disabled().with_llm(LlmOcr::new(&base, "test-key", "vision-test"));

    let (data, provider) = service
        .parse(&[0xFF, 0xD8, 0xFF, 0x00], "image/jpeg")
        .await
        .expect("parsed");

    assert_eq!(provider, "llm");
    assert_eq!(data.merchant.as_deref(), Some("Indomaret"));
    assert_eq!(data.amount, Some(24_225.0));
    assert_eq!(data.items.len(), 1);

    let requests = seen.0.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let body = &requests[0];
    assert_eq!(body["model"], "vision-test");
    assert_eq!(body["response_format"]["type"], "json_object");
    let url = body["messages"][1]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,"));
}

#[tokio::test]
async fn llm_errors_become_a_gateway_error() {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async { (axum::http::StatusCode::TOO_MANY_REQUESTS, "slow down") }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let service =
        OcrService::disabled().with_llm(LlmOcr::new(&format!("http://{addr}/v1"), "k", "m"));
    let error = service
        .parse(&[0xFF, 0xD8, 0xFF, 0x00], "image/jpeg")
        .await
        .expect_err("provider error");
    assert!(matches!(error, uangku_api::error::AppError::BadGateway(_)));
}
