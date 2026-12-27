use acheron_core::user::Progress;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use kronos_http::{ApiError, ApiResult, Json, Path, Query};
use serde::{Deserialize, Serialize};

use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::check_id;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    limit: Option<u32>,
    cursor: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    items: Vec<Progress>,
    next_cursor: Option<String>,
}

/// The cursor is the time of the last entry in microseconds, the precision of the database.
fn parse_cursor(cursor: &str) -> ApiResult<DateTime<Utc>> {
    cursor
        .parse()
        .ok()
        .and_then(DateTime::from_timestamp_micros)
        .ok_or_else(|| ApiError::bad_request("invalid cursor"))
}

pub async fn list(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> AppResult<Json<History>> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::validation("the limit is not valid")
            .field("limit", format!("must be between 1 and {MAX_LIMIT}"))
            .into());
    }
    let before = query.cursor.as_deref().map(parse_cursor).transpose()?;
    let mut items = state.store.history(viewer.id(), before, limit + 1).await?;
    let more = items.len() > limit as usize;
    items.truncate(limit as usize);
    let next_cursor = items
        .last()
        .filter(|_| more)
        .map(|p| p.updated_at.timestamp_micros().to_string());
    let seen = viewer.seen(&state).await?;
    items.retain(|p| seen.has(&p.title_id));
    Ok(Json(History { items, next_cursor }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveQuery {
    video_id: Option<String>,
}

pub async fn remove(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<String>,
    Query(query): Query<RemoveQuery>,
) -> AppResult<StatusCode> {
    check_id("titleId", &title_id)?;
    if let Some(video) = &query.video_id {
        check_id("videoId", video)?;
    }
    state
        .store
        .delete_progress(viewer.id(), &title_id, query.video_id.as_deref())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
