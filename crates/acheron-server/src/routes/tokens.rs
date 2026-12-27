//! Personal API tokens in the JSON of the kit (`platform/tokens.ts`).

use std::collections::BTreeSet;

use acheron_core::access::CATALOG;
use acheron_core::user::ApiToken;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, TimeDelta, Utc};
use kronos_auth::{AuthMethod, Principal, generate_api_token};
use kronos_http::{ApiError, ApiResult, Json, Path};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;
use crate::tokens::TokenOwner;

const PREFIX_LEN: usize = 10;
const MAX_NAME_LEN: usize = 64;
const MAX_DAYS: i64 = 3650;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TokenRecord {
    id: Uuid,
    subject: String,
    username: String,
    display_name: Option<String>,
    groups: Vec<String>,
    name: String,
    token_prefix: String,
    scopes: Option<Vec<String>>,
    expires_at: Option<DateTime<Utc>>,
    last_used_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl TokenRecord {
    fn new(token: ApiToken, owner: &Principal) -> Self {
        Self {
            id: token.id,
            subject: owner.subject.clone(),
            username: owner.username.clone(),
            display_name: owner.display_name.clone(),
            groups: owner.groups.clone(),
            name: token.name,
            token_prefix: token.token_prefix,
            scopes: token.scopes,
            expires_at: token.expires_at,
            last_used_at: token.last_used_at,
            created_at: token.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TokenList {
    tokens: Vec<TokenRecord>,
}

pub async fn list(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<TokenList>> {
    let tokens = state.store.list_tokens(viewer.account()).await?;
    Ok(Json(TokenList {
        tokens: tokens
            .into_iter()
            .map(|t| TokenRecord::new(t, &viewer.0))
            .collect(),
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateToken {
    name: String,
    scopes: Option<Vec<String>>,
    expires_in_days: Option<i64>,
}

/// The only answer that contains the token itself.
#[derive(Debug, Serialize)]
pub struct CreatedToken {
    token: String,
    record: TokenRecord,
}

pub async fn create(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<CreateToken>,
) -> AppResult<(StatusCode, Json<CreatedToken>)> {
    // A token could otherwise outlive its own revocation and drop its limits.
    if viewer.0.method == AuthMethod::ApiToken {
        return Err(ApiError::forbidden("API tokens cannot create tokens").into());
    }
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
        return Err(ApiError::validation("the name is not valid")
            .field("name", format!("must be 1 to {MAX_NAME_LEN} characters"))
            .into());
    }
    let created_at = Utc::now();
    let expires_at = match body.expires_in_days {
        None => None,
        Some(days) if (1..=MAX_DAYS).contains(&days) => Some(created_at + TimeDelta::days(days)),
        Some(_) => {
            return Err(ApiError::validation("the expiry is not valid")
                .field("expiresInDays", format!("must be between 1 and {MAX_DAYS}"))
                .into());
        }
    };
    let scopes = body
        .scopes
        .map(|scopes| check_scopes(&viewer, scopes))
        .transpose()?;

    let (token, hash) = generate_api_token();
    let stored = ApiToken {
        id: Uuid::new_v4(),
        name: name.to_owned(),
        token_prefix: token.chars().take(PREFIX_LEN).collect(),
        scopes: scopes.clone(),
        created_at,
        expires_at,
        last_used_at: None,
    };
    let owner =
        serde_json::to_value(TokenOwner::new(&viewer.0, scopes)).map_err(ApiError::internal)?;
    state
        .store
        .create_token(viewer.account(), &stored, &hash, &owner)
        .await?;
    let record = TokenRecord::new(stored, &viewer.0);
    Ok((StatusCode::CREATED, Json(CreatedToken { token, record })))
}

fn check_scopes(viewer: &Viewer, scopes: Vec<String>) -> ApiResult<Vec<String>> {
    let scopes: BTreeSet<_> = scopes.into_iter().collect();
    if scopes.is_empty() {
        return Err(ApiError::validation("the scopes are not valid")
            .field("scopes", "must contain at least one permission"));
    }
    for scope in &scopes {
        if !CATALOG.is_valid(scope) {
            return Err(ApiError::validation("the scopes are not valid")
                .field("scopes", "unknown permission"));
        }
        viewer.require(scope)?;
    }
    Ok(scopes.into_iter().collect())
}

pub async fn remove(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    state.store.delete_token(viewer.account(), id).await?;
    Ok(StatusCode::NO_CONTENT)
}
