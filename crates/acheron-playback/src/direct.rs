//! `direct` sessions: the unchanged file with range requests.

use std::path::Path;

use acheron_core::ports::MediaBody;
use acheron_core::{CoreError, CoreResult};
use futures_util::StreamExt;
use reqwest::StatusCode;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, HeaderMap, RANGE};
use tokio::fs::File;
use url::Url;

use crate::body;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRange {
    /// `bytes=start-[end]`, end inclusive.
    From(u64, Option<u64>),
    /// `bytes=-length`
    Suffix(u64),
}

impl ByteRange {
    /// `None` for everything that is not a single valid range; such a header is ignored (RFC 9110).
    fn parse(header: &str) -> Option<Self> {
        let (start, end) = header
            .trim()
            .strip_prefix("bytes=")?
            .trim()
            .split_once('-')?;
        let number = |text: &str| {
            text.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| text.parse::<u64>().ok())
                .flatten()
        };
        match (start, end) {
            ("", length) => number(length).map(Self::Suffix),
            (start, "") => number(start).map(|s| Self::From(s, None)),
            (start, end) => {
                let (start, end) = (number(start)?, number(end)?);
                (start <= end).then_some(Self::From(start, Some(end)))
            }
        }
    }

    /// First and last byte in a file of `size` bytes, `None` if it does not contain the range.
    fn within(self, size: u64) -> Option<(u64, u64)> {
        let last = size.checked_sub(1)?;
        match self {
            Self::From(start, end) => {
                (start <= last).then(|| (start, end.map_or(last, |e| e.min(last))))
            }
            Self::Suffix(0) => None,
            Self::Suffix(length) => Some((size.saturating_sub(length), last)),
        }
    }

    fn header(self) -> String {
        match self {
            Self::From(start, None) => format!("bytes={start}-"),
            Self::From(start, Some(end)) => format!("bytes={start}-{end}"),
            Self::Suffix(length) => format!("bytes=-{length}"),
        }
    }
}

pub async fn local(path: &Path, content_type: &str, range: Option<&str>) -> CoreResult<MediaBody> {
    let gone = |error: std::io::Error| {
        tracing::warn!(%error, "library file cannot be opened");
        CoreError::NotFound("file".into())
    };
    let file = File::open(path).await.map_err(gone)?;
    let size = file.metadata().await.map_err(gone)?.len();
    let (status, start, length, content_range) = match range.and_then(ByteRange::parse) {
        None => (200, 0, size, None),
        Some(range) => {
            let Some((start, end)) = range.within(size) else {
                return Ok(body::unsatisfiable(content_type, Some(size)));
            };
            let content_range = format!("bytes {start}-{end}/{size}");
            (206, start, end - start + 1, Some(content_range))
        }
    };
    Ok(MediaBody {
        status,
        content_type: content_type.to_owned(),
        content_length: Some(length),
        content_range,
        accept_ranges: true,
        body: body::section(file, start, length).await.map_err(gone)?,
    })
}

/// The content type comes from the probe: a type chosen by the upstream, such as `text/html`,
/// would run in the origin of Acheron.
pub async fn remote(
    client: &reqwest::Client,
    url: &Url,
    headers: &[(String, String)],
    content_type: &str,
    range: Option<&str>,
) -> CoreResult<MediaBody> {
    let mut request = HeaderMap::new();
    for (name, value) in headers {
        if let (Ok(name), Ok(value)) = (
            name.parse::<reqwest::header::HeaderName>(),
            value.parse::<reqwest::header::HeaderValue>(),
        ) {
            request.insert(name, value);
        }
    }
    request.insert(
        ACCEPT_ENCODING,
        reqwest::header::HeaderValue::from_static("identity"),
    );
    request.remove(RANGE);
    if let Some(range) = range.and_then(ByteRange::parse)
        && let Ok(value) = range.header().parse()
    {
        request.insert(RANGE, value);
    }
    let response = client
        .get(url.clone())
        .headers(request)
        .send()
        .await
        .map_err(|error| {
            tracing::warn!(error = %error.without_url(), "relay failed");
            CoreError::Upstream("The source stopped responding.".into())
        })?;
    let text = |name| {
        let value = response.headers().get(name)?;
        value.to_str().ok().map(str::to_owned)
    };
    let status = response.status();
    match status {
        StatusCode::OK | StatusCode::PARTIAL_CONTENT => {}
        StatusCode::RANGE_NOT_SATISFIABLE => {
            let size =
                text(CONTENT_RANGE).and_then(|range| range.strip_prefix("bytes */")?.parse().ok());
            return Ok(body::unsatisfiable(content_type, size));
        }
        _ => {
            tracing::warn!(%status, "relay refused");
            return Err(CoreError::Upstream(
                "The source refused the request.".into(),
            ));
        }
    }
    Ok(MediaBody {
        status: status.as_u16(),
        content_type: content_type.to_owned(),
        content_length: text(CONTENT_LENGTH).and_then(|l| l.parse().ok()),
        content_range: text(CONTENT_RANGE),
        accept_ranges: true,
        body: response
            .bytes_stream()
            .map(|chunk| chunk.map_err(|e| std::io::Error::other(e.without_url())))
            .boxed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let within = |header: &str| ByteRange::parse(header).map(|r| r.within(100));
        assert_eq!(within("bytes=0-"), Some(Some((0, 99))));
        assert_eq!(within("bytes=10-19"), Some(Some((10, 19))));
        assert_eq!(within("bytes=90-500"), Some(Some((90, 99))));
        assert_eq!(within("bytes=-10"), Some(Some((90, 99))));
        assert_eq!(within("bytes=-500"), Some(Some((0, 99))));
        assert_eq!(within("bytes=100-"), Some(None));
        assert_eq!(within("bytes=-0"), Some(None));
        for ignored in [
            "bytes=5-2",
            "bytes=-",
            "bytes=a-b",
            "items=0-1",
            "bytes=0-1,5-6",
            "bytes=+1-2",
            "bytes=0-1\r\nX: y",
        ] {
            assert_eq!(ByteRange::parse(ignored), None, "{ignored}");
        }
        assert_eq!(ByteRange::From(0, None).within(0), None);
    }
}
