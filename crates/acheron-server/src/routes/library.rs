use acheron_core::access::{LIBRARY_MANAGE, LIBRARY_READ};
use acheron_core::media::{FileMatch, LibraryFile, MediaKind, ScanStatus};
use axum::extract::State;
use axum::http::StatusCode;
use kronos_http::{ApiError, ApiResult, Json, Path, Query};
use serde::Deserialize;
use uuid::Uuid;

use super::Items;
use crate::access::Viewer;
use crate::domain::extras::Extras;
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::{check_id, is_local};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FileState {
    #[default]
    All,
    Matched,
    Unmatched,
}

#[derive(Debug, Deserialize)]
pub struct FilesQuery {
    #[serde(default)]
    state: FileState,
}

pub async fn files(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(query): Query<FilesQuery>,
) -> AppResult<Json<Items<LibraryFile>>> {
    viewer.require(LIBRARY_READ)?;
    let mut items = state.store.library_files().await?;
    Extras::new(state.store.title_extras().await?).apply_to_files(&mut items);
    items.retain(|f| match query.state {
        FileState::All => true,
        FileState::Matched => f.title_id.is_some(),
        FileState::Unmatched => f.title_id.is_none(),
    });
    items.sort_by(|a, b| (&a.folder, &a.path).cmp(&(&b.folder, &b.path)));
    Ok(Json(Items { items }))
}

fn check_match(new: &FileMatch) -> ApiResult<()> {
    let Some(title_id) = &new.title_id else {
        return Ok(());
    };
    check_id("titleId", title_id)?;
    if is_local(title_id) {
        return Err(ApiError::validation("the match is not valid")
            .field("titleId", "must be a title of a catalog"));
    }
    if new.kind == MediaKind::Series && (new.season.is_none() || new.episode.is_none()) {
        return Err(ApiError::validation("the match is not valid")
            .field("episode", "a series needs season and episode"));
    }
    Ok(())
}

pub async fn set_match(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<FileMatch>,
) -> AppResult<Json<LibraryFile>> {
    viewer.require(LIBRARY_MANAGE)?;
    check_match(&body)?;
    Ok(Json(state.library.set_match(id, body).await?))
}

pub async fn scan_status(
    viewer: Viewer,
    State(state): State<AppState>,
) -> AppResult<Json<ScanStatus>> {
    viewer.require(LIBRARY_READ)?;
    Ok(Json(state.library.status().await))
}

pub async fn start_scan(viewer: Viewer, State(state): State<AppState>) -> AppResult<StatusCode> {
    viewer.require(LIBRARY_MANAGE)?;
    if !state.library.is_configured() {
        return Err(ApiError::unavailable("No library is set up").into());
    }
    state.library.start_scan().await?;
    Ok(StatusCode::ACCEPTED)
}
