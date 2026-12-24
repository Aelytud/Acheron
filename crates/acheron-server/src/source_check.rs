//! State of AIOStreams for the status page.

use std::sync::Arc;
use std::time::Duration;

use acheron_core::ports::StreamSource;
use serde::Serialize;
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::error::public_message;

/// The status page shall not wait as long as a search for sources may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// AIOStreams limits the rate of checks, and the status page asks again and again.
const REUSE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
pub struct SourceStatus {
    configured: bool,
    ok: bool,
    version: Option<String>,
    error: Option<String>,
}

/// Remembers the last result. The lock is held during a check, so that simultaneous requests
/// share one.
#[derive(Debug, Clone, Default)]
pub struct SourceCheck(Arc<Mutex<Option<(Instant, SourceStatus)>>>);

impl SourceCheck {
    pub async fn status(&self, sources: &dyn StreamSource) -> SourceStatus {
        if !sources.is_configured() {
            return SourceStatus {
                configured: false,
                ok: false,
                version: None,
                error: None,
            };
        }
        let mut last = self.0.lock().await;
        if let Some((at, status)) = &*last
            && at.elapsed() < REUSE
        {
            return status.clone();
        }
        let status = check(sources).await;
        *last = Some((Instant::now(), status.clone()));
        status
    }
}

async fn check(sources: &dyn StreamSource) -> SourceStatus {
    let (version, error) = match tokio::time::timeout(CHECK_TIMEOUT, sources.check()).await {
        Ok(Ok(version)) => (Some(version), None),
        Ok(Err(err)) => (None, Some(public_message(&err))),
        Err(_) => (None, Some("AIOStreams did not answer in time".to_owned())),
    };
    SourceStatus {
        configured: true,
        ok: error.is_none(),
        version,
        error,
    }
}
