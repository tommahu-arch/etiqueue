//! Serves the browser files built into the program.

use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../../target/site"]
// So that checks and tests work before the browser part has been built.
#[allow_missing = true]
struct Site;

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn accepts(headers: &HeaderMap, encoding: &str) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|item| item.trim() == encoding)
}

/// Sends a file, using its precompressed copy if the browser takes it.
pub async fn serve(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    for (encoding, suffix) in [("br", ".br"), ("gzip", ".gz")] {
        if accepts(&headers, encoding)
            && let Some(file) = Site::get(&format!("{path}{suffix}"))
        {
            return (
                [
                    (header::CONTENT_TYPE, content_type(path)),
                    (header::CONTENT_ENCODING, encoding),
                    (header::VARY, "Accept-Encoding"),
                ],
                file.data,
            )
                .into_response();
        }
    }
    match Site::get(path) {
        Some(file) => ([(header::CONTENT_TYPE, content_type(path))], file.data).into_response(),
        None => (StatusCode::NOT_FOUND, "Not found").into_response(),
    }
}
