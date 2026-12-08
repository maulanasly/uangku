//! Receipt OCR providers. Images never reach the browser's provider keys: the API
//! calls a local RapidOCR sidecar first and falls back to an OpenAI-compatible
//! vision model when configured (ADR-0006).

use std::{env, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};

use crate::{
    error::{AppError, AppResult},
    receipt_parser::{ReceiptData, parse_lines, parse_llm_json},
};

pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Local,
    Llm,
    /// Local first, then the LLM when the local engine fails or finds no text.
    Auto,
    /// Replays bundled text; used by tests and the browser click-through only.
    Fixture,
}

impl Mode {
    fn from_env(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "llm" => Mode::Llm,
            "fixture" => Mode::Fixture,
            "local" => Mode::Local,
            _ => Mode::Auto,
        }
    }
}

#[derive(Clone)]
pub struct LocalOcr {
    client: reqwest::Client,
    url: String,
}

impl LocalOcr {
    pub fn new(base_url: &str) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("HTTP client builds"),
            url: format!("{}/ocr", base_url.trim_end_matches('/')),
        }
    }

    /// Returns the joined text and the sidecar's full response (lines with boxes and
    /// scores when the sidecar reports them).
    async fn read(&self, bytes: &[u8], mime: &str) -> Result<(String, Value), String> {
        let response = self
            .client
            .post(&self.url)
            .header(reqwest::header::CONTENT_TYPE, mime)
            .body(bytes.to_vec())
            .send()
            .await
            .map_err(|e| format!("local OCR unreachable: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("local OCR returned {status}"));
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("local OCR returned invalid JSON: {e}"))?;
        let text = body
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "local OCR returned no text".to_string())?;
        Ok((text, body))
    }
}

#[derive(Clone)]
pub struct LlmOcr {
    client: reqwest::Client,
    url: String,
    api_key: String,
    model: String,
}

impl LlmOcr {
    pub fn new(base_url: &str, api_key: &str, model: &str) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .expect("HTTP client builds"),
            url: format!("{}/chat/completions", base_url.trim_end_matches('/')),
            api_key: api_key.to_string(),
            model: model.to_string(),
        }
    }

    fn body(&self, bytes: &[u8], mime: &str) -> Value {
        let image = BASE64.encode(bytes);
        json!({
            "model": self.model,
            "temperature": 0,
            "response_format": { "type": "json_object" },
            "messages": [
                {
                    "role": "system",
                    "content": "You read photos of shop receipts, including Indonesian ones \
                        (Rupiah, PPN/PB1, diskon, 'Jumlah', 'Kembalian'). Reply with one JSON object \
                        and nothing else. Skip subtotal, tax, discount, total, payment, change, and \
                        QR rows from `items`. Include every purchased line item, including cancelled \
                        ones with status 'cancelled'."
                },
                {
                    "role": "user",
                    "content": [
                        { "type": "text", "text": LLM_JSON_SCHEMA_HINT },
                        { "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{image}") } }
                    ]
                }
            ]
        })
    }

    async fn content(&self, bytes: &[u8], mime: &str) -> Result<String, String> {
        let response = self
            .client
            .post(&self.url)
            .bearer_auth(&self.api_key)
            .json(&self.body(bytes, mime))
            .send()
            .await
            .map_err(|e| format!("LLM unreachable: {e}"))?;
        let status = response.status();
        let body: Value = response
            .json()
            .await
            .map_err(|e| format!("LLM returned a non-JSON response: {e}"))?;
        if !status.is_success() {
            let message = body
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("no detail");
            return Err(format!("LLM returned {status}: {message}"));
        }
        body.pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "LLM returned no content".to_string())
    }
}

const LLM_JSON_SCHEMA_HINT: &str = r#"Return JSON with these keys:
merchant (string), date (ISO 8601 string), amount (number, the final total paid),
items (array of {name, quantity, unitPrice, total, status}), store_address, receipt_id,
payment_method, subtotal, total_discount, change_due. Use numbers, not formatted strings."#;

/// The provider used by tests and the browser click-through: replays text instead
/// of calling a network service, so CI stays offline and deterministic.
#[derive(Clone)]
pub struct FixtureOcr {
    pub text: String,
}

impl FixtureOcr {
    pub fn from_file(path: &str) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
            panic!("fixture OCR text {path} is readable: {e}");
        });
        Self { text }
    }
}

/// Everything one parse produced, kept together so a scan can be stored for training.
#[derive(Debug)]
pub struct OcrOutcome {
    pub receipt: ReceiptData,
    /// Which engine produced `receipt`: `local`, `llm`, or `fixture`.
    pub provider: &'static str,
    /// The local engine's full response (text, lines, boxes, scores). Kept even when
    /// auto mode fell back to the LLM, because those failures are the useful examples.
    pub local_ocr: Option<Value>,
}

#[derive(Clone)]
pub struct OcrService {
    pub mode: Mode,
    local: Option<LocalOcr>,
    llm: Option<LlmOcr>,
    fixture: Option<FixtureOcr>,
}

impl OcrService {
    pub fn from_env() -> Self {
        let mode = Mode::from_env(&env::var("UANGKU_OCR_PROVIDER").unwrap_or_default());
        // The fixture provider lets the browser click-through exercise scanning
        // without a sidecar or network provider.
        let fixture = env::var("UANGKU_OCR_FIXTURE_TEXT")
            .ok()
            .or_else(|| {
                env::var("UANGKU_OCR_FIXTURE_FILE")
                    .ok()
                    .and_then(|path| std::fs::read_to_string(path).ok())
            })
            .map(|text| FixtureOcr { text });
        Self {
            mode,
            local: Some(LocalOcr::new(
                &env::var("UANGKU_OCR_LOCAL_URL")
                    .unwrap_or_else(|_| "http://127.0.0.1:8090".into()),
            )),
            llm: llm_from_env(),
            fixture,
        }
    }

    pub fn disabled() -> Self {
        Self {
            mode: Mode::Auto,
            local: None,
            llm: None,
            fixture: None,
        }
    }

    pub fn with_fixture(text: impl Into<String>) -> Self {
        Self {
            mode: Mode::Fixture,
            local: None,
            llm: None,
            fixture: Some(FixtureOcr { text: text.into() }),
        }
    }

    pub fn with_llm(mut self, llm: LlmOcr) -> Self {
        self.llm = Some(llm);
        self
    }

    pub fn with_local(mut self, local: LocalOcr) -> Self {
        self.local = Some(local);
        self
    }

    /// Returns the parsed draft and the provider that produced it.
    pub async fn parse(&self, bytes: &[u8], mime: &str) -> AppResult<(ReceiptData, &'static str)> {
        let outcome = self.parse_detailed(bytes, mime).await?;
        Ok((outcome.receipt, outcome.provider))
    }

    /// Like [`Self::parse`], also returning the local engine's raw response.
    pub async fn parse_detailed(&self, bytes: &[u8], mime: &str) -> AppResult<OcrOutcome> {
        match self.mode {
            Mode::Fixture => {
                let fixture = self
                    .fixture
                    .as_ref()
                    .ok_or_else(|| AppError::validation("no OCR fixture is configured"))?;
                let mut data = text_to_receipt(&fixture.text);
                data.raw_text = Some(fixture.text.clone());
                Ok(OcrOutcome {
                    receipt: data,
                    provider: "fixture",
                    local_ocr: Some(json!({ "text": fixture.text })),
                })
            }
            Mode::Local => {
                let (receipt, raw) = self.local_only(bytes, mime).await?;
                Ok(OcrOutcome {
                    receipt,
                    provider: "local",
                    local_ocr: Some(raw),
                })
            }
            Mode::Llm => Ok(OcrOutcome {
                receipt: self.llm_only(bytes, mime).await?,
                provider: "llm",
                local_ocr: None,
            }),
            Mode::Auto => {
                let mut local_ocr = None;
                if self.local.is_some() {
                    match self.local_only(bytes, mime).await {
                        Ok((receipt, raw))
                            if !receipt.items.is_empty() || receipt.amount.is_some() =>
                        {
                            return Ok(OcrOutcome {
                                receipt,
                                provider: "local",
                                local_ocr: Some(raw),
                            });
                        }
                        Ok((_, raw)) => {
                            tracing::info!("local OCR found no total; trying the LLM");
                            local_ocr = Some(raw);
                        }
                        Err(error) => tracing::warn!(?error, "local OCR failed; trying the LLM"),
                    }
                }
                if self.llm.is_some() {
                    return Ok(OcrOutcome {
                        receipt: self.llm_only(bytes, mime).await?,
                        provider: "llm",
                        local_ocr,
                    });
                }
                Err(AppError::ServiceUnavailable(
                    "no OCR provider is configured; set UANGKU_LLM_BASE_URL or run the local sidecar"
                        .into(),
                ))
            }
        }
    }

    async fn local_only(&self, bytes: &[u8], mime: &str) -> AppResult<(ReceiptData, Value)> {
        let local = self
            .local
            .as_ref()
            .ok_or_else(|| AppError::ServiceUnavailable("local OCR is not configured".into()))?;
        let (text, raw) = local
            .read(bytes, mime)
            .await
            .map_err(AppError::BadGateway)?;
        let mut data = text_to_receipt(&text);
        data.raw_text = Some(text);
        Ok((data, raw))
    }

    async fn llm_only(&self, bytes: &[u8], mime: &str) -> AppResult<ReceiptData> {
        let llm = self
            .llm
            .as_ref()
            .ok_or_else(|| AppError::ServiceUnavailable("no LLM is configured".into()))?;
        let content = llm
            .content(bytes, mime)
            .await
            .map_err(AppError::BadGateway)?;
        match parse_llm_json(&content) {
            Some(mut data) => {
                data.raw_text = Some(content);
                Ok(data)
            }
            // A model that ignores the schema but returns plain text still parses.
            None => {
                let mut data = text_to_receipt(&content);
                data.raw_text = Some(content);
                Ok(data)
            }
        }
    }
}

fn llm_from_env() -> Option<LlmOcr> {
    let base = env::var("UANGKU_LLM_BASE_URL")
        .ok()
        .filter(|v| !v.is_empty())?;
    let key = env::var("UANGKU_LLM_API_KEY")
        .ok()
        .filter(|v| !v.is_empty())?;
    let model = env::var("UANGKU_LLM_MODEL").unwrap_or_else(|_| "gpt-4o-mini".into());
    Some(LlmOcr::new(&base, &key, &model))
}

fn text_to_receipt(text: &str) -> ReceiptData {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    parse_lines(&lines)
}

/// Checks the first bytes rather than trusting the client's content type.
pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_image_signatures() {
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0x00]), Some("image/jpeg"));
        assert_eq!(
            image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some("image/png")
        );
        assert_eq!(image_mime(b"RIFF\0\0\0\0WEBP"), Some("image/webp"));
        assert_eq!(image_mime(b"%PDF-1.7"), None);
        assert_eq!(image_mime(b""), None);
    }

    #[test]
    fn llm_request_carries_a_data_url_and_the_schema_hint() {
        let llm = LlmOcr::new("https://example.test/v1", "secret", "vision-model");
        let body = llm.body(&[0xFF, 0xD8, 0xFF, 0x01], "image/jpeg");
        assert_eq!(body["model"], "vision-model");
        assert_eq!(body["temperature"], 0);
        let url = body["messages"][1]["content"][1]["image_url"]["url"]
            .as_str()
            .expect("data url");
        assert!(url.starts_with("data:image/jpeg;base64,"));
        let text = body["messages"][1]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("merchant"));
        assert!(text.contains("items"));
        assert!(
            !body.to_string().contains("secret"),
            "key goes in a header only"
        );
        assert_eq!(llm.url, "https://example.test/v1/chat/completions");
    }

    #[tokio::test]
    async fn fixture_mode_replays_text() {
        let service =
            OcrService::with_fixture("INDOMARET\nTOTAL 24.225\nTUNAI 25.000\nKEMBALI 775");
        let (data, provider) = service.parse(b"", "image/jpeg").await.expect("parsed");
        assert_eq!(provider, "fixture");
        assert_eq!(data.merchant.as_deref(), Some("INDOMARET"));
        assert_eq!(data.amount, Some(24_225.0));
    }

    #[tokio::test]
    async fn unconfigured_auto_mode_is_a_service_error() {
        let service = OcrService {
            mode: Mode::Auto,
            local: None,
            llm: None,
            fixture: None,
        };
        let error = service
            .parse(b"", "image/jpeg")
            .await
            .expect_err("no provider");
        assert!(matches!(error, AppError::ServiceUnavailable(_)));
    }
}
