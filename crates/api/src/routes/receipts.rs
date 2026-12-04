use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    routing::post,
};
use serde::Serialize;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
    ocr::{MAX_IMAGE_BYTES, image_mime},
    receipt_parser::ReceiptData,
};

#[derive(Serialize)]
pub struct ParseResponse {
    /// Which engine produced the draft: `local`, `llm`, or `fixture`.
    pub provider: &'static str,
    pub receipt: ReceiptData,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/receipts/parse", post(parse))
        // A little headroom over the image cap for multipart boundaries and headers.
        .layer(DefaultBodyLimit::max(MAX_IMAGE_BYTES + 64 * 1024))
}

async fn parse(
    State(state): State<AppState>,
    user: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<ParseResponse>> {
    state
        .ocr_limit
        .check(&user.id)
        .map_err(AppError::TooManyRequests)?;

    let mut image: Option<(Vec<u8>, String)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::validation(format!("malformed upload: {e}")))?
    {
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
    let (receipt, provider) = state.ocr.parse(&bytes, &mime).await?;
    Ok(Json(ParseResponse { provider, receipt }))
}
