use axum::{
    http::{header, HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// Frontend files are embedded in the binary. After changes under `web/` run `touch src/assets.rs`.
#[derive(RustEmbed)]
#[folder = "web/"]
struct Web;

pub async fn serve(path: &str) -> Response {
    serve_with_headers(path, None).await
}

async fn serve_with_headers(path: &str, req_headers: Option<&HeaderMap>) -> Response {
    let Some(file) = Web::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let etag = format!("\"{}\"", hex::encode(file.metadata.sha256_hash()));
    if let Some(inm) = req_headers.and_then(|h| h.get(header::IF_NONE_MATCH)).and_then(|v| v.to_str().ok()) {
        if inm.split(',').map(str::trim).any(|tag| tag == etag || tag == "*") {
            return ([(header::ETAG, etag)], StatusCode::NOT_MODIFIED).into_response();
        }
    }
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("kit/fonts/") || path.starts_with("icons/") {
        "public, max-age=2592000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, mime.as_ref().to_string()),
            (header::CACHE_CONTROL, cache.to_string()),
            (header::ETAG, etag),
        ],
        file.data.into_owned(),
    )
        .into_response()
}

/// Static files, `/` serves the app shell. Unknown paths fall back to the shell for hash-less deep links.
pub async fn handler(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if Web::get(path).is_some() {
        return serve_with_headers(path, Some(&headers)).await;
    }
    if path.starts_with("api/") || path.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_with_headers("index.html", Some(&headers)).await
}
