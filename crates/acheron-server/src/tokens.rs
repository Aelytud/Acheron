//! `Authorization: Bearer kt_...` tokens for kronos-auth, backed by the store.

use std::sync::Arc;

use acheron_core::ports::Store;
use async_trait::async_trait;
use kronos_auth::{ApiTokenIdentity, ApiTokenVerifier, Principal, hash_api_token};
use serde::{Deserialize, Serialize};

/// Owner of a token as stored next to its hash.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenOwner {
    subject: String,
    username: String,
    display_name: Option<String>,
    groups: Vec<String>,
    /// Permissions the token is limited to, `None` = everything the owner may do.
    scopes: Option<Vec<String>>,
}

impl TokenOwner {
    pub fn new(principal: &Principal, scopes: Option<Vec<String>>) -> Self {
        Self {
            subject: principal.subject.clone(),
            username: principal.username.clone(),
            display_name: principal.display_name.clone(),
            groups: principal.groups.clone(),
            scopes,
        }
    }
}

/// Verifies API tokens; kronos-auth then reduces the permissions of the owner to the scopes.
pub struct StoreTokenVerifier(pub Arc<dyn Store>);

#[async_trait]
impl ApiTokenVerifier for StoreTokenVerifier {
    async fn verify(&self, token: &str) -> anyhow::Result<Option<ApiTokenIdentity>> {
        let Some(owner) = self.0.find_token(&hash_api_token(token)).await? else {
            return Ok(None);
        };
        let owner: TokenOwner = serde_json::from_value(owner)?;
        Ok(Some(ApiTokenIdentity {
            subject: owner.subject,
            username: owner.username,
            display_name: owner.display_name,
            groups: owner.groups,
            scopes: owner.scopes,
        }))
    }
}
