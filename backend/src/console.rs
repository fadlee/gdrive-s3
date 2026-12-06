use axum::{
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../frontend/build/"]
struct Console;

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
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
