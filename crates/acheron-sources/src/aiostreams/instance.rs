//! HTTP API of one AIOStreams instance.

use std::time::Duration;

use acheron_core::config::AioStreamsConfig;
use acheron_core::media::MediaKind;
use moka::future::Cache;
use reqwest::Client;
use serde_json::Value;
use url::Url;

use crate::http::{Failure, Upstream, is_http};
use crate::{cache, json, text};

/// Metrics label.
const LABEL: &str = "aiostreams";
/// Everything but a search is answered from memory or the database of the instance.
const SHORT_TIMEOUT: Duration = Duration::from_secs(5);
const PUBLIC_URL_TTL: Duration = Duration::from_hours(1);
const TOKEN_TTL: Duration = Duration::from_hours(24);
/// The user API is rate limited, and the status page asks often.
const VERIFIED_TTL: Duration = Duration::from_mins(5);

pub struct Instance {
    search: Upstream,
    api: Upstream,
    base: Url,
    uuid: String,
    password: String,
    token: Cache<(), String>,
    /// Holds an entry while the credentials count as accepted.
    verified: Cache<(), ()>,
    public_url: Cache<(), Option<Url>>,
}

/// Interesting part of `/api/v1/status`.
pub struct Status {
    pub version: String,
    pub search_disabled: bool,
    public_url: Option<Url>,
}

impl Instance {
    /// `None` without URL and credentials.
    pub fn new(client: &Client, config: &AioStreamsConfig) -> Option<Self> {
        let mut base = config.url.clone().filter(is_http)?;
        if !config.is_configured() {
            return None;
        }
        base.set_query(None);
        base.set_fragment(None);
        let timeout = Duration::from_secs(config.timeout_secs);
        Some(Self {
            search: Upstream::new(client, LABEL, timeout),
            api: Upstream::new(client, LABEL, timeout.min(SHORT_TIMEOUT)),
            base,
            uuid: config.uuid.clone(),
            password: config.password.clone(),
            token: cache::plain(1, TOKEN_TTL),
            verified: cache::plain(1, VERIFIED_TTL),
            public_url: cache::plain(1, PUBLIC_URL_TTL),
        })
    }

    /// Data of a search over all addons of the config.
    pub async fn search(&self, kind: MediaKind, video_id: &str) -> Result<Value, Failure> {
        let mut url = self.at("api/v1/search").ok_or(Failure::Malformed)?;
        url.query_pairs_mut()
            .append_pair("type", kind.as_str())
            .append_pair("id", video_id);
        let request = self
            .search
            .get(url)
            .basic_auth(&self.uuid, Some(&self.password));
        self.search.send(request, read_envelope).await
    }

    pub async fn status(&self) -> Result<Status, Failure> {
        let url = self.at("api/v1/status").ok_or(Failure::Malformed)?;
        let request = self.api.get(url);
        self.api
            .send(request, |status, body| {
                let data = read_envelope(status, body)?;
                Ok(Status {
                    version: json::text(&data, &["version"]).ok_or(Failure::Malformed)?,
                    search_disabled: data["settings"]["searchApiDisabled"] == true,
                    public_url: json::text(&data["settings"], &["baseUrl"])
                        .and_then(|url| Url::parse(&url).ok())
                        .filter(is_http),
                })
            })
            .await
    }

    /// Public base URL of the instance, if it tells one.
    pub async fn public_url(&self) -> Option<Url> {
        let status = async { self.status().await.map(|status| status.public_url) };
        self.public_url
            .try_get_with((), status)
            .await
            .unwrap_or_default()
    }

    /// Manifest of the config as Stremio addon, and the token in its path.
    pub async fn manifest_url(&self) -> Result<(Url, String), Failure> {
        let token = self
            .token
            .try_get_with((), self.fetch_token())
            .await
            .map_err(|failure| Failure::clone(&failure))?;
        let path = format!(
            "stremio/{}/{}/manifest.json",
            text::encode(&self.uuid),
            text::encode(&token)
        );
        let url = self.at(&path).ok_or(Failure::Malformed)?;
        Ok((url, token))
    }

    /// Drops a token the instance no longer accepts, unless it was replaced meanwhile.
    pub async fn forget_token(&self, refused: &str) {
        if self.token.get(&()).await.as_deref() == Some(refused) {
            self.token.invalidate(&()).await;
        }
    }

    /// Fails if the instance refuses the credentials. Only success is remembered.
    pub async fn verify_credentials(&self) -> Result<(), Failure> {
        self.verified
            .try_get_with((), async { self.fetch_token().await.map(drop) })
            .await
            .map_err(|failure| Failure::clone(&failure))
    }

    async fn fetch_token(&self) -> Result<String, Failure> {
        let url = self.at("api/v1/user").ok_or(Failure::Malformed)?;
        let request = self
            .api
            .get(url)
            .basic_auth(&self.uuid, Some(&self.password));
        self.api
            .send(request, |status, body| {
                let data = read_envelope(status, body)?;
                json::text(&data, &["encryptedPassword"]).ok_or(Failure::Malformed)
            })
            .await
    }

    /// URL the server can use for `raw`: relative URLs and those with the public base URL are
    /// moved to the configured one. `None` if it is not http(s).
    pub fn reachable_url(&self, raw: &str, public: Option<&Url>) -> Option<Url> {
        let raw = raw.trim();
        let url = match Url::parse(raw) {
            Ok(url) => url,
            Err(url::ParseError::RelativeUrlWithoutBase)
                if !raw.is_empty() && !raw.starts_with("//") =>
            {
                return self.at(raw);
            }
            Err(_) => return None,
        };
        if !is_http(&url) {
            return None;
        }
        Some(
            public
                .and_then(|public| self.at(below(&url, public)?))
                .unwrap_or(url),
        )
    }

    fn at(&self, path: &str) -> Option<Url> {
        let base = self.base.as_str().trim_end_matches('/');
        Url::parse(&format!("{base}/{}", path.trim_start_matches('/'))).ok()
    }
}

/// Path and query of `url` relative to `base`.
fn below<'a>(url: &'a Url, base: &Url) -> Option<&'a str> {
    if url.origin() != base.origin() {
        return None;
    }
    let rest = url[url::Position::BeforePath..].strip_prefix(base.path().trim_end_matches('/'))?;
    rest.starts_with('/').then_some(rest)
}

/// Unwraps `{ success, detail, data, error }`.
pub fn read_envelope(status: u16, mut body: Value) -> Result<Value, Failure> {
    if (200..300).contains(&status) && body["success"] == true {
        return Ok(body["data"].take());
    }
    Err(envelope_failure(status, &body))
}

/// Failure described by an error envelope, or by the status alone.
pub fn envelope_failure(status: u16, body: &Value) -> Failure {
    let error = &body["error"];
    match json::text(error, &["code"]).as_deref() {
        Some("USER_INVALID_DETAILS" | "UNAUTHORIZED" | "ENCRYPTION_ERROR") => Failure::Unauthorized,
        Some("RATE_LIMIT_EXCEEDED") => Failure::RateLimited,
        Some("NOT_FOUND") => Failure::NotFound,
        _ => match json::text(error, &["message"]).or_else(|| json::text(body, &["error"])) {
            Some(message) if status != 429 => Failure::Rejected(text::message(&message)),
            _ if (200..300).contains(&status) => Failure::Malformed,
            _ => Failure::from_status(status),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(base: &str) -> Instance {
        let config = AioStreamsConfig {
            url: Some(Url::parse(base).unwrap()),
            uuid: "u".into(),
            password: "p".into(),
            ..AioStreamsConfig::default()
        };
        Instance::new(&Client::new(), &config).unwrap()
    }

    #[test]
    fn urls_are_moved_to_the_configured_base() {
        let instance = instance("http://aio.svc:3000/sub/");
        let public = Url::parse("https://aio.example.org/x").unwrap();
        let moved = |raw: &str| {
            instance
                .reachable_url(raw, Some(&public))
                .map(|url| url.to_string())
        };
        assert_eq!(
            moved("https://aio.example.org/x/api/p?a=%2F").as_deref(),
            Some("http://aio.svc:3000/sub/api/p?a=%2F")
        );
        assert_eq!(
            moved("/api/p?a=1").as_deref(),
            Some("http://aio.svc:3000/sub/api/p?a=1")
        );
        for foreign in [
            "https://aio.example.org/xy/api",
            "https://aio.example.org:8443/x/api",
            "https://cdn.example.org/x/api",
        ] {
            assert_eq!(moved(foreign).as_deref(), Some(foreign));
        }
        for refused in [
            "file:///etc/passwd",
            "magnet:?xt=1",
            "//evil/x",
            "",
            "http://",
        ] {
            assert_eq!(moved(refused), None, "{refused}");
        }
    }
}
