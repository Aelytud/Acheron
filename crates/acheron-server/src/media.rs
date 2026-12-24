//! `MediaBody` as an HTTP response.

use acheron_core::ports::MediaBody;
use axum::body::Body;
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
};
use axum::response::Response;

use crate::error::AppResult;

const PLAYLIST_TYPE: &str = "application/vnd.apple.mpegurl";

pub const NEVER: &str = "private, no-store";
/// Segments do not change, but belong to one session.
pub const SHORT: &str = "private, max-age=300";

pub fn respond(media: MediaBody, cache: &'static str) -> AppResult<Response> {
    let mut response = Response::builder()
        .status(media.status)
        .header(CONTENT_TYPE, safe_type(&media.content_type))
        .header(CACHE_CONTROL, cache);
    if let Some(length) = media.content_length {
        response = response.header(CONTENT_LENGTH, length);
    }
    if let Some(range) = media.content_range {
        response = response.header(CONTENT_RANGE, range);
    }
    if media.accept_ranges {
        response = response.header(ACCEPT_RANGES, "bytes");
    }
    Ok(response
        .body(Body::from_stream(media.body))
        .map_err(kronos_http::ApiError::internal)?)
}

/// The type of a relayed file comes from a foreign server. Served from our origin, `text/html`
/// would run scripts with the session of the person.
fn safe_type(content_type: &str) -> &str {
    let lower = content_type.to_ascii_lowercase();
    if lower.starts_with("video/") || lower.starts_with("audio/") || lower == PLAYLIST_TYPE {
        content_type
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_media_types_are_passed_on() {
        assert_eq!(safe_type("video/mp4"), "video/mp4");
        assert_eq!(safe_type(PLAYLIST_TYPE), PLAYLIST_TYPE);
        assert_eq!(safe_type("text/html"), "application/octet-stream");
        assert_eq!(safe_type("image/svg+xml"), "application/octet-stream");
    }
}
