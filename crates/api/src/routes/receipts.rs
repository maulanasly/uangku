use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    routing::post,
};
use serde::Serialize;

use crate::{
    AppState,
    auth::Space,
    error::{AppError, AppResult},
    ocr::{MAX_IMAGE_BYTES, image_mime},
    receipt_parser::ReceiptData,
};

#[derive(Serialize)]
pub struct ParseResponse {
    /// Which engine produced the draft: `local`, `llm`, or `fixture`.
    pub provider: &'static str,
    pub receipt: ReceiptData,
    /// Set when this scan was kept for training; send it back with the saved
    /// transaction to turn the scan into a labelled example.
    #[serde(rename = "scanId")]
    pub scan_id: Option<String>,
    /// The transaction an earlier scan of this same photo was saved as.
    #[serde(rename = "previousTransactionId")]
    pub previous_transaction_id: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/receipts/parse", post(parse))
        // A little headroom over the image cap for multipart boundaries and headers.
        .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 64 * 1024))
}

async fn parse(
    State(state): State<AppState>,
    space: Space,
    mut multipart: Multipart,
) -> AppResult<Json<ParseResponse>> {
    state
        .ocr_limit
        .check(&space.user.id)
        .map_err(AppError::TooManyRequests)?;

    let mut image: Option<(Vec<u8>, String)> = None;
    // `purpose=list` marks a photo of a shopping list, not a receipt: it is parsed
    // the same way but never kept as receipt training data.
    let mut receipt = true;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::validation(format!("malformed upload: {e}")))?
    {
        if field.name() == Some("purpose") {
            let value = field.text().await.unwrap_or_default();
            receipt = value.trim() != "list";
            continue;
        }
        if field.name() != Some("image") {
            continue;
        }
        let declared = field.content_type().unwrap_or("").to_string();
        let bytes = field
            .bytes()
            .await
            .map_err(|e| AppError::validation(format!("could not read the image: {e}")))?;
        if bytes.is_empty() {
            return Err(AppError::validation("the image is empty"));
        }
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(AppError::validation(format!(
                "the image is larger than {} MB",
                MAX_IMAGE_BYTES / (1024 * 1024)
            )));
        }
        // Trust the bytes, not the declared type.
        let mime = image_mime(&bytes).ok_or_else(|| {
            AppError::UnsupportedMediaType(format!(
                "expected a JPEG, PNG, or WebP image (got '{declared}')"
            ))
        })?;
        image = Some((bytes.to_vec(), mime.to_string()));
    }

    let (bytes, mime) = image.ok_or_else(|| AppError::validation("attach an `image` file"))?;
    let outcome = state.ocr.parse_detailed(&bytes, &mime).await?;

    // Capture is best effort: a full disk must not cost the user their draft.
    let mut scan_id = None;
    let mut previous_transaction_id = None;
    if let Some(capture) = state
        .scan_capture
        .as_ref()
        .filter(|c| receipt && c.enabled_for(&space.user))
    {
        match capture
            .record(&state.pool, &space, bytes, &mime, &outcome)
            .await
        {
            Ok((id, previous)) => {
                scan_id = Some(id);
                previous_transaction_id = previous;
            }
            Err(error) => tracing::warn!(%error, "could not keep the receipt scan"),
        }
    }

    Ok(Json(ParseResponse {
        provider: outcome.provider,
        receipt: outcome.receipt,
        scan_id,
        previous_transaction_id,
    }))
}
