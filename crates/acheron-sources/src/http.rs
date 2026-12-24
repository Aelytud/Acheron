//! JSON requests with limits, metrics and errors that contain no URLs.

use std::time::{Duration, Instant};

use acheron_core::{CoreError, CoreResult};
use reqwest::redirect::Policy;
use reqwest::{Client, RequestBuilder};
use serde_json::Value;
use url::Url;

const USER_AGENT: &str = concat!("Acheron/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REDIRECTS: usize = 5;
/// The largest real answers are series with thousands of episodes, a few MB.
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

/// HTTP client to be shared by all upstream clients.
pub fn http_client() -> CoreResult<Client> {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT_TIMEOUT)
        .redirect(Policy::limited(MAX_REDIRECTS))
        .build()
        .map_err(|e| CoreError::Internal(anyhow::Error::new(e).context("HTTP client")))
}

pub fn is_http(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

/// Why an upstream request failed. The texts complete a sentence that starts with a name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("did not answer in time")]
    Timeout,
    #[error("cannot be reached")]
    Unreachable,
    #[error("refused the credentials")]
    Unauthorized,
    #[error("received too many requests, try again in a moment")]
    RateLimited,
    #[error("does not know this entry")]
    NotFound,
    #[error("answered with error {0}")]
    Status(u16),
    /// Message of the upstream, already cleaned.
    #[error("reported: {0}")]
    Rejected(String),
    #[error("sent an answer that is too large")]
    TooLarge,
    #[error("sent an answer that Acheron does not understand")]
    Malformed,
}

impl Failure {
    pub fn from_status(status: u16) -> Self {
        match status {
            401 | 403 => Self::Unauthorized,
            404 | 410 => Self::NotFound,
            408 | 504 => Self::Timeout,
            429 => Self::RateLimited,
            other => Self::Status(other),
        }
    }

    pub fn into_core(self, upstream: &str) -> CoreError {
        CoreError::Upstream(format!("{upstream} {self}"))
    }

    fn outcome(&self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Unreachable => "unreachable",
            Self::Unauthorized => "unauthorized",
            Self::RateLimited => "rate_limited",
            Self::NotFound => "not_found",
            Self::Status(_) | Self::Rejected(_) => "error",
            Self::TooLarge | Self::Malformed => "invalid",
        }
    }
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            Self::Unreachable
        }
    }
}

/// One upstream service.
#[derive(Clone)]
pub struct Upstream {
    client: Client,
    /// Value of the metrics label.
    label: String,
    timeout: Duration,
}

impl Upstream {
    pub fn new(client: &Client, label: &str, timeout: Duration) -> Self {
        Self {
            client: client.clone(),
            label: label.to_owned(),
            timeout,
        }
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn get(&self, url: Url) -> RequestBuilder {
        self.client.get(url).timeout(self.timeout)
    }

    /// Sends the request; `read` judges status and body (`Null` if the body is not JSON).
    pub async fn send<T>(
        &self,
        request: RequestBuilder,
        read: impl FnOnce(u16, Value) -> Result<T, Failure> + Send,
    ) -> Result<T, Failure> {
        let start = Instant::now();
        let result = match fetch(request).await {
            Ok((status, body)) => read(status, body),
            Err(failure) => Err(failure),
        };
        let outcome = result.as_ref().err().map_or("ok", Failure::outcome);
        let labels = [
            ("upstream", self.label.clone()),
            ("outcome", outcome.to_owned()),
        ];
        metrics::counter!("acheron_upstream_requests_total", &labels).increment(1);
        metrics::histogram!("acheron_upstream_request_duration_seconds", &labels)
            .record(start.elapsed().as_secs_f64());
        result
    }
}

async fn fetch(request: RequestBuilder) -> Result<(u16, Value), Failure> {
    let mut response = request.send().await?;
    let status = response.status();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err(Failure::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    match serde_json::from_slice(&body) {
        Ok(value) => Ok((status.as_u16(), value)),
        Err(_) if status.is_success() => Err(Failure::Malformed),
        Err(_) => Ok((status.as_u16(), Value::Null)),
    }
}
