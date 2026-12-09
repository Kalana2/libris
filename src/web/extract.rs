//! Our own extractors. Each works exactly like the axum extractor it wraps,
//! but a rejected request (invalid JSON, a missing field, no `Content-Type`,
//! a non-numeric ID, a malformed date) becomes an `ApiError`, so every error
//! the API sends has the same `{"error", "message"}` shape.

use axum::extract::FromRequest;
use axum::extract::FromRequestParts;

use super::error::ApiError;

/// A JSON request body, like `axum::Json<T>`.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(ApiError))]
pub struct AppJson<T>(pub T);

/// A value from the URL path, like `axum::extract::Path<T>`.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(ApiError))]
pub struct AppPath<T>(pub T);

/// Values from the query string, like `axum::extract::Query<T>`.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(ApiError))]
pub struct AppQuery<T>(pub T);
