use axum::{
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../frontend/build/"]
struct Console;

/// Path prefix of the console and its API. S3 bucket names must start with a lowercase
/// letter or digit, so no path-style S3 request ever starts with it.
pub const PREFIX: &str = "/_";

pub async fn serve(uri: Uri) -> Response {
    let path = uri
        .path()
        .strip_prefix(PREFIX)
        .unwrap_or_default()
        .trim_start_matches('/');
    match Console::get(path) {
        Some(file) => (
            [(
                header::CONTENT_TYPE,
                mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .essence_str(),
            )],
            file.data,
        )
            .into_response(),
        // Client-side routes use the SPA shell; missing assets and API routes do not.
        None if path == "_app"
            || path.starts_with("_app/")
            || path == "api"
            || path.starts_with("api/") =>
        {
            StatusCode::NOT_FOUND.into_response()
        }
        None => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            &include_bytes!("../../frontend/build/index.html")[..],
        )
            .into_response(),
    }
}
