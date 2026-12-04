//! Serves the built SvelteKit SPA from inside the API binary.
//!
//! Enabled with `--features embed-web`; requires `apps/web/build` to exist at
//! compile time (`npm run build`). Unknown paths fall back to `index.html` so
//! client-side routes such as `/transactions/123` work on a hard refresh, while
//! unknown `/api/*` paths keep returning JSON 404 instead of the SPA shell.

use axum::{
    http::{HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../apps/web/build"]
struct Assets;

const IMMUTABLE_PREFIX: &str = "_app/immutable/";

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    if path.starts_with("api/") || path == "health" || path == "ready" {
        return not_found();
    }

    let requested = if path.is_empty() { "index.html" } else { path };

    if let Some(file) = Assets::get(requested) {
        return asset(requested, file.data.into_owned());
    }

    // A missing file (favicon.ico, a stale chunk) must 404, not receive the HTML shell.
    let last_segment = requested.rsplit('/').next().unwrap_or_default();
    if last_segment.contains('.') {
        return not_found();
    }

    match Assets::get("index.html") {
        Some(file) => asset("index.html", file.data.into_owned()),
        None => not_found(),
    }
}

fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "error": { "code": "not_found", "message": "not found" }
        })),
    )
        .into_response()
}

fn asset(path: &str, bytes: Vec<u8>) -> Response {
    // SvelteKit fingerprints everything under `_app/immutable/`, so those can be
    // cached forever; the HTML shell must always be revalidated.
    let cache = if path.starts_with(IMMUTABLE_PREFIX) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };

    let mime = mime_guess::from_path(path).first_or_octet_stream();
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_str(mime.as_ref())
                    .unwrap_or(HeaderValue::from_static("application/octet-stream")),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
        ],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn serves_the_shell_and_spa_fallbacks() {
        let root = serve(Uri::from_static("/")).await;
        assert_eq!(root.status(), StatusCode::OK);
        let content_type = root.headers().get(header::CONTENT_TYPE).unwrap();
        assert_eq!(content_type, "text/html");

        let nested = serve(Uri::from_static("/transactions/abc")).await;
        assert_eq!(nested.status(), StatusCode::OK);
        assert_eq!(
            nested.headers().get(header::CONTENT_TYPE).unwrap(),
            "text/html"
        );
    }

    #[tokio::test]
    async fn missing_files_are_404_not_the_shell() {
        for uri in ["/favicon.ico", "/_app/immutable/chunks/gone.js"] {
            let response = serve(Uri::from_static(uri)).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        }
    }

    #[tokio::test]
    async fn unknown_api_paths_stay_json_404() {
        let response = serve(Uri::from_static("/api/nope")).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/json"
        );
    }

    #[tokio::test]
    async fn immutable_assets_are_cached_and_typed() {
        // Any fingerprinted file from the build; skip when the folder is empty.
        let Some(path) = Assets::iter().find(|p| p.starts_with(IMMUTABLE_PREFIX)) else {
            return;
        };
        let response = serve(Uri::from_static(Box::leak(
            format!("/{path}").into_boxed_str(),
        )))
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
    }
}
