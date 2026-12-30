use axum::{
    http::{HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// Frontend files are embedded in the binary. After changes under `web/` run `touch src/assets.rs`.
#[derive(RustEmbed)]
#[folder = "web/"]
struct Web;

pub async fn serve(path: &str) -> Response {
    serve_with_headers(path, HeaderMap::new()).await
}

/// Das Kit hängt die Version an jede Adresse. Ohne sie speichert der Service Worker nichts.
async fn serve_with_headers(path: &str, headers: HeaderMap) -> Response {
    match format!("/{path}").parse::<Uri>() {
        Ok(uri) => bauhaus_kit::assets::serve::<Web>(uri, headers).await,
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Static files, `/` serves the app shell. Unknown paths fall back to the shell for hash-less deep links.
pub async fn handler(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if Web::get(path).is_some() {
        return serve_with_headers(path, headers).await;
    }
    if path.starts_with("api/") || path.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_with_headers("index.html", headers).await
}
