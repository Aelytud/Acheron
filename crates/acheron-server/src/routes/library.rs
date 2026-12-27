use std::collections::BTreeMap;

use acheron_core::access::{LIBRARY_MANAGE, LIBRARY_READ, RBAC_MANAGE, RBAC_READ};
use acheron_core::media::{FileMatch, LibraryFile, MediaKind, ScanStatus};
use axum::extract::State;
use axum::http::StatusCode;
use kronos_http::{ApiError, ApiResult, Json, Path, Query};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Items;
use crate::access::Viewer;
use crate::domain::extras::Extras;
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::{check_id, is_local};

const MAX_GROUPS: usize = 100;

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
    viewer.require_library()?;
    let mut items = viewer.library(&state).await?;
    Extras::new(state.store.title_extras().await?).apply_to_files(&mut items);
    items.retain(|f| match query.state {
        FileState::All => true,
        FileState::Matched => f.title_id.is_some(),
        FileState::Unmatched => f.title_id.is_none(),
    });
    items.sort_by(|a, b| (&a.folder, &a.path).cmp(&(&b.folder, &b.path)));
    Ok(Json(Items { items }))
}

/// A folder of the library, or a directory at any depth in it, and the groups it is shared with.
#[derive(Debug, Default, Serialize)]
pub struct SharedFolder {
    folder: String,
    files: usize,
    groups: Vec<String>,
}

pub async fn folders(
    viewer: Viewer,
    State(state): State<AppState>,
) -> AppResult<Json<Items<SharedFolder>>> {
    viewer.require(RBAC_READ)?;
    let mut found: BTreeMap<String, SharedFolder> = BTreeMap::new();
    for file in state.store.library_files().await? {
        let inside = file.path.match_indices('/');
        let inside = inside.map(|(end, _)| format!("{}/{}", file.folder, &file.path[..end]));
        for folder in std::iter::once(file.folder.clone()).chain(inside) {
            found.entry(folder).or_default().files += 1;
        }
    }
    // Also those that are gone, so that their groups can be taken away.
    for (folder, group) in state.store.folder_groups().await? {
        found.entry(folder).or_default().groups.push(group);
    }
    let items = found
        .into_iter()
        .map(|(folder, shared)| SharedFolder { folder, ..shared })
        .collect();
    Ok(Json(Items { items }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareFolder {
    folder: String,
    groups: Vec<String>,
}

pub async fn share_folder(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<ShareFolder>,
) -> AppResult<StatusCode> {
    viewer.require(RBAC_MANAGE)?;
    let is_name = |text: &str, max: usize| {
        !text.trim().is_empty() && text.len() <= max && !text.chars().any(char::is_control)
    };
    if !is_name(&body.folder, 1000) {
        return Err(ApiError::validation("the folder is not valid")
            .field("folder", "must be 1 to 1000 printable characters")
            .into());
    }
    if body.groups.len() > MAX_GROUPS || !body.groups.iter().all(|g| is_name(g, 200)) {
        return Err(ApiError::validation("the groups are not valid")
            .field("groups", format!("must be at most {MAX_GROUPS} names"))
            .into());
    }
    state
        .store
        .save_folder_groups(&body.folder, &body.groups)
        .await?;
    Ok(StatusCode::NO_CONTENT)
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
