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
                let mut local_error = None;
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
                        Err(error) => {
                            tracing::warn!(?error, "local OCR failed; trying the LLM");
                            local_error = Some(error);
                        }
                    }
                }
                if self.llm.is_some() {
                    return Ok(OcrOutcome {
                        receipt: self.llm_only(bytes, mime).await?,
                        provider: "llm",
                        local_ocr,
                    });
                }
                // Busy or restarting is worth trying again; not being set up is not.
                Err(local_error.unwrap_or_else(|| AppError::ServiceUnavailable(
                    "no OCR provider is configured; set UANGKU_LLM_BASE_URL or run the local sidecar"
                        .into(),
                )))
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
        let data = receipt_from_local(&text, &raw);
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
                crate::receipt_enrich::enrich(&mut data, &content);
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

/// Parses a local engine response, preferring rows rebuilt from line boxes over the
/// engine's own line order. Falls back to `text` when the response has no boxes.
///
/// Curled paper can put every price half a line from its item, and the boxes alone do
/// not say which neighbour it belongs to. The receipt does: its items add up to its
/// total. So when they do not, other tilts are tried, and kept only if they do.
pub fn receipt_from_local(text: &str, raw: &Value) -> ReceiptData {
    let lines = raw.get("lines").and_then(Value::as_array);
    let read = |tilt: f64| lines.and_then(|lines| rows_at_tilt(lines, tilt));
    let Some(rows) = read(0.0) else {
        return rows_to_receipt(text);
    };
    let first = rows_to_receipt(&rows);
    if adds_up(&first) {
        return first;
    }
    OTHER_TILTS
        .into_iter()
        .filter_map(read)
        .filter(|other| *other != rows)
        .map(|other| rows_to_receipt(&other))
        .find(|other| adds_up(other) && other.amount == first.amount)
        .unwrap_or(first)
}

/// Whether the items add up to the printed subtotal, or to the total when there is none,
/// within rounding. The parser's own check allows 1%, which a missing item can hide in.
fn adds_up(receipt: &ReceiptData) -> bool {
    let Some(expected) = receipt.subtotal.or(receipt.amount) else {
        return false;
    };
    let sum: f64 = receipt.items.iter().map(|item| item.total).sum();
    !receipt.items.is_empty()
        && receipt.reconciliation_warning.is_none()
        && (sum - expected).abs() <= f64::max(2.0, receipt.items.len() as f64)
}

/// Slopes added to a photo's own, nearest first.
const OTHER_TILTS: [f64; 6] = [0.02, -0.02, 0.04, -0.04, 0.06, -0.06];

fn rows_to_receipt(rows: &str) -> ReceiptData {
    // The engine reads the same print as either; the parser knows the plain ones.
    let rows = rows.replace('×', "X").replace('：', ":").replace('，', ",");
    let mut data = text_to_receipt(&rows);
    data.raw_text = Some(rows);
    data
}

struct Fragment<'a> {
    text: &'a str,
    left: f64,
    right: f64,
    center_x: f64,
    center_y: f64,
    height: f64,
    /// Slope of the top edge, used to estimate how tilted the photo is.
    slope: Option<f64>,
}

fn fragment(line: &Value) -> Option<Fragment<'_>> {
    let text = line.get("text")?.as_str()?.trim();
    let points: Vec<(f64, f64)> = line
        .get("box")?
        .as_array()?
        .iter()
        .map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))
        .collect::<Option<_>>()?;
    let [top_left, top_right, bottom_right, bottom_left] = points.as_slice() else {
        return None;
    };
    let height = ((bottom_left.1 - top_left.1) + (bottom_right.1 - top_right.1)) / 2.0;
    let width = top_right.0 - top_left.0;
    if text.is_empty() || height <= 0.0 || width <= 0.0 {
        return None;
    }
    Some(Fragment {
        text,
        left: top_left.0.min(bottom_left.0),
        right: top_right.0.max(bottom_right.0),
        center_x: points.iter().map(|p| p.0).sum::<f64>() / 4.0,
        center_y: points.iter().map(|p| p.1).sum::<f64>() / 4.0,
        height,
        // Short boxes ("1", "Rp") give noisy angles; only wide ones vote.
        slope: (width >= 3.0 * height).then(|| (top_right.1 - top_left.1) / width),
    })
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some(values[values.len() / 2])
}

/// Rebuilds printed rows from OCR line boxes.
///
/// Detection engines return each column of a receipt row as a separate box
/// (`POP MIE 75G`, `1`, `4900`, `4,900`), so their line order splits one item into
/// four lines the parser cannot reassemble. Boxes whose vertical centres agree
/// (after removing the photo's tilt) are joined left to right with spaces.
///
/// Paper curls, so a price can sit as close to the next row as to its own. The surest
/// pairs are therefore joined first, and no row takes two boxes of the same column: once
/// the next row has its price, this one can only belong here.
///
/// Returns `None` when any line lacks a usable box, so callers keep the engine text.
pub fn text_from_boxes(lines: &[Value]) -> Option<String> {
    rows_at_tilt(lines, 0.0)
}

/// [`text_from_boxes`], with `tilt` added to the slope the boxes show.
fn rows_at_tilt(lines: &[Value], tilt: f64) -> Option<String> {
    let mut fragments: Vec<Fragment> = lines.iter().map(fragment).collect::<Option<_>>()?;
    let slope = median(fragments.iter().filter_map(|f| f.slope).collect()).unwrap_or(0.0) + tilt;
    let line_height = median(fragments.iter().map(|f| f.height).collect())?;
    drop_strays(&mut fragments, line_height);
    if fragments.is_empty() {
        return None;
    }
    let tolerance = line_height * ROW_TOLERANCE;
    let level = |f: &Fragment| f.center_y - slope * f.center_x;
    fragments.sort_by(|a, b| level(a).total_cmp(&level(b)));
    // Paper curls, so a row follows the slope of the lines around it, not the photo's.
    let local: Vec<f64> = fragments
        .iter()
        .map(|f| {
            let near = fragments
                .iter()
                .filter(|g| (level(g) - level(f)).abs() <= 3.0 * line_height)
                .filter_map(|g| g.slope)
                .collect();
            median(near).map_or(slope, |s| s + tilt)
        })
        .collect();

    let mut pairs = Vec::new();
    for (i, a) in fragments.iter().enumerate() {
        for (j, b) in fragments.iter().enumerate().skip(i + 1) {
            if level(b) - level(a) > 2.0 * tolerance {
                break;
            }
            // How far `b` is from where `a`'s row runs at `b`'s position, and back.
            let along = (local[i] + local[j]) / 2.0;
            let apart = (b.center_y - a.center_y - along * (b.center_x - a.center_x)).abs();
            if apart <= tolerance {
                pairs.push((apart, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Each fragment starts as its own row; `row_of` follows it through the joins.
    let mut rows: Vec<Vec<usize>> = (0..fragments.len()).map(|i| vec![i]).collect();
    let mut row_of: Vec<usize> = (0..fragments.len()).collect();
    for (_, i, j) in pairs {
        let (into, from) = (row_of[i], row_of[j]);
        let clash = into == from
            || rows[into].iter().any(|&a| {
                rows[from]
                    .iter()
                    .any(|&b| same_column(&fragments[a], &fragments[b]))
            });
        if clash {
            continue;
        }
        let moved = std::mem::take(&mut rows[from]);
        for &member in &moved {
            row_of[member] = into;
        }
        rows[into].extend(moved);
    }

    let mut rows: Vec<(f64, Vec<usize>)> = rows
        .into_iter()
        .filter(|row| !row.is_empty())
        .map(|row| {
            let sum: f64 = row.iter().map(|&i| level(&fragments[i])).sum();
            (sum / row.len() as f64, row)
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(
        rows.into_iter()
            .map(|(_, mut row)| {
                row.sort_by(|&a, &b| fragments[a].left.total_cmp(&fragments[b].left));
                row.iter()
                    .map(|&i| fragments[i].text)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// Drops a scrap or two read from the background: short, and well clear of the columns
/// every other line of the receipt sits in.
fn drop_strays(fragments: &mut Vec<Fragment>, line_height: f64) {
    if fragments.len() < 10 {
        return;
    }
    let mut lefts: Vec<f64> = fragments.iter().map(|f| f.left).collect();
    let mut rights: Vec<f64> = fragments.iter().map(|f| f.right).collect();
    lefts.sort_by(f64::total_cmp);
    rights.sort_by(f64::total_cmp);
    let (from, to) = (lefts[lefts.len() / 20], rights[rights.len() * 19 / 20]);
    let margin = 4.0 * line_height;
    fragments.retain(|f| {
        let short = f.text.chars().count() <= 3;
        !(short && (f.left > to + margin || f.right < from - margin))
    });
}

/// How far apart, in line heights, two boxes of one row may be.
const ROW_TOLERANCE: f64 = 0.5;

/// Printed above one another rather than side by side. A small overlap is the
/// detector's margin around the text.
fn same_column(a: &Fragment, b: &Fragment) -> bool {
    // A lone `:` or `@` sits in the margin of the word beside it.
    let punctuation = |f: &Fragment| !f.text.chars().any(char::is_alphanumeric);
    if punctuation(a) || punctuation(b) {
        return false;
    }
    let overlap = a.right.min(b.right) - a.left.max(b.left);
    overlap > 0.5 * (a.right - a.left).min(b.right - b.left)
}

/// The ported parser, then the web-only clean-up (ADR-0008).
fn text_to_receipt(text: &str) -> ReceiptData {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut data = parse_lines(&lines);
    crate::receipt_enrich::enrich(&mut data, text);
    data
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
