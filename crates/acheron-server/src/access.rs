//! Permission checks of the handlers.

use acheron_core::access::{LIBRARY_READ, WATCH};
use acheron_core::language;
use axum::extract::FromRequestParts;
use axum::http::header::ACCEPT_LANGUAGE;
use axum::http::request::Parts;
use kronos_auth::Principal;
use kronos_http::{ApiError, ApiResult};

use crate::titles::is_local;

/// A signed-in person with `media.watch`, the base permission of every endpoint.
#[derive(Debug, Clone)]
pub struct Viewer(pub Principal, Option<String>);

impl Viewer {
    /// Key of everything stored for the person.
    pub fn id(&self) -> &str {
        &self.0.subject
    }

    /// Language of the account, else the first one of the browser.
    pub fn language(&self) -> String {
        [self.0.locale.as_deref(), self.1.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(|l| l.split([',', ';']).next())
            .find_map(|l| language::normalize(l).filter(|l| l != "*"))
            .unwrap_or_else(|| "en".to_owned())
    }

    pub fn reads_library(&self) -> bool {
        self.0.has_permission(LIBRARY_READ)
    }

    /// Lists saved earlier may still name videos of the library.
    pub fn sees(&self, title_id: &str) -> bool {
        self.reads_library() || !is_local(title_id)
    }

    pub fn require(&self, permission: &str) -> ApiResult<()> {
        self.0.require_permission(permission)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Viewer {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let principal =
            <Principal as FromRequestParts<S>>::from_request_parts(parts, state).await?;
        principal.require_permission(WATCH)?;
        let browser = parts
            .headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        Ok(Self(principal, browser))
    }
}
