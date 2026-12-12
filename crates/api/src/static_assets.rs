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
use base64::{Engine, engine::general_purpose::STANDARD};
use rust_embed::RustEmbed;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

#[derive(RustEmbed)]
#[folder = "../../apps/web/build"]
struct Assets;

const IMMUTABLE_PREFIX: &str = "_app/immutable/";

/// Only the app's own files may run or load. The shell has one inline script, which
/// SvelteKit writes, so it is allowed by hash: a script injected into a page is not.
static POLICY: LazyLock<HeaderValue> = LazyLock::new(|| {
    let shell = Assets::get("index.html").map(|f| f.data.into_owned());
    let html = String::from_utf8_lossy(shell.as_deref().unwrap_or_default()).into_owned();
    let hashes: String = inline_scripts(&html)
        .iter()
        .map(|s| {
            format!(
                " 'sha256-{}'",
                STANDARD.encode(Sha256::digest(s.as_bytes()))
            )
        })
        .collect();
    HeaderValue::from_str(&format!(
        "default-src 'self'; script-src 'self'{hashes}; style-src 'self' 'unsafe-inline'; \
         img-src 'self' blob: data:; object-src 'none'; base-uri 'self'; form-action 'self'; \
         frame-ancestors 'none'"
    ))
    .expect("the policy is a valid header")
});

/// Bodies of `<script>` elements without a `src`.
fn inline_scripts(html: &str) -> Vec<&str> {
    html.split("<script")
        .skip(1)
        .filter_map(|rest| {
            let (attributes, rest) = rest.split_once('>')?;
            let (body, _) = rest.split_once("</script>")?;
            (!attributes.contains("src=")).then_some(body)
        })
        .collect()
}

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
            (header::CONTENT_SECURITY_POLICY, POLICY.clone()),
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
    async fn the_policy_allows_the_shells_script_by_hash_only() {
        let root = serve(Uri::from_static("/")).await;
        let policy = root.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.contains("script-src 'self' 'sha256-"), "{policy}");
        assert!(!policy.contains("script-src 'self' 'unsafe-inline'"));
        assert_eq!(
            inline_scripts("<script src=\"a.js\"></script><script type=\"x\">b()</script>"),
            ["b()"]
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
