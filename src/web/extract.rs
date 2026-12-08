//! Our own JSON body extractor.

use axum::extract::FromRequest;

use super::error::ApiError;

/// Works exactly like axum's `Json<T>`, but a bad body (invalid JSON, a
/// missing field, a wrong type, no `Content-Type`) becomes an `ApiError`, so
/// every error the API sends has the same `{"error", "message"}` shape.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(ApiError))]
pub struct AppJson<T>(pub T);
