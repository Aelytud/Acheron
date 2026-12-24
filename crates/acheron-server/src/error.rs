//! `CoreError` as a problem response with a stable code.

use acheron_core::CoreError;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kronos_http::ApiError;

pub type AppResult<T> = Result<T, AppError>;

/// Error of a handler; exists because `CoreError` and `ApiError` belong to other crates.
#[derive(Debug)]
pub struct AppError(ApiError);

impl From<ApiError> for AppError {
    fn from(err: ApiError) -> Self {
        Self(err)
    }
}

impl From<CoreError> for AppError {
    fn from(err: CoreError) -> Self {
        Self(match err {
            CoreError::NotFound(_) => ApiError::not_found(err.to_string()),
            CoreError::Invalid(text) => ApiError::validation(text),
            CoreError::Conflict(text) => ApiError::conflict(text),
            CoreError::Upstream(text) => ApiError::bad_gateway(text),
            CoreError::Unavailable(text) => ApiError::unavailable(text),
            CoreError::Internal(source) => ApiError::internal(source),
        })
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

/// The stream left the cache of the server; the client lists the streams again.
pub fn stream_expired() -> AppError {
    AppError(
        ApiError::new(StatusCode::NOT_FOUND, "stream_expired")
            .detail("This source is no longer available, list the sources again"),
    )
}

pub fn no_streams() -> AppError {
    AppError(
        ApiError::new(StatusCode::NOT_FOUND, "no_streams")
            .detail("No source was found for this title"),
    )
}

/// Error of `Player::open` once no other source is tried.
pub fn open_failed(err: CoreError) -> AppError {
    match err {
        CoreError::Unavailable(text) => AppError(
            ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "too_many_sessions").detail(text),
        ),
        CoreError::Internal(source) => AppError(ApiError::internal(source)),
        other => AppError(
            ApiError::new(StatusCode::BAD_GATEWAY, "source_unplayable").detail(other.to_string()),
        ),
    }
}

/// Text of an error that is part of a successful answer. Internal causes only go to the log.
pub fn public_message(err: &CoreError) -> String {
    if let CoreError::Internal(source) = err {
        tracing::error!(error = %format!("{source:#}"), "internal error");
        return "Something went wrong on the server".to_owned();
    }
    err.to_string()
}
