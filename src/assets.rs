use axum::{
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// Frontend files are embedded in the binary. After changes under `web/` run `touch src/assets.rs`.
#[derive(RustEmbed)]
#[folder = "web/"]
struct Web;

pub async fn serve(path: &str) -> Response {
    let Some(file) = Web::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("fonts/") || path.starts_with("icons/") {
        "public, max-age=2592000, immutable"
    } else {
        "no-cache"
    };
    (
        [(header::CONTENT_TYPE, mime.as_ref().to_string()), (header::CACHE_CONTROL, cache.to_string())],
        file.data.into_owned(),
    )
        .into_response()
}

/// Static files, `/` serves the app shell. Unknown paths fall back to the shell for hash-less deep links.
pub async fn handler(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if Web::get(path).is_some() {
        return serve(path).await;
    }
    if path.starts_with("api/") || path.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve("index.html").await
}
