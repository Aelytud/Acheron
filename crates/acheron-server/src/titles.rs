//! Title data joined with the files of the library.

use acheron_core::CoreError;
use acheron_core::media::{LOCAL_PREFIX, LibraryFile, MediaKind, TitleDetail};
use kronos_http::{ApiError, ApiResult};

use crate::access::Viewer;
use crate::domain::extras::apply_to_detail;
use crate::domain::library;
use crate::error::AppResult;
use crate::state::AppState;

const MAX_ID_LEN: usize = 200;

pub struct LoadedTitle {
    pub detail: TitleDetail,
    /// Files the viewer may play.
    pub files: Vec<LibraryFile>,
}

pub fn is_local(title_id: &str) -> bool {
    title_id.starts_with(LOCAL_PREFIX)
}

pub fn local_id(file: &LibraryFile) -> String {
    format!("{LOCAL_PREFIX}{}", file.id)
}

/// Under which title a file is shown.
pub fn shown_id(file: &LibraryFile) -> String {
    file.title_id.clone().unwrap_or_else(|| local_id(file))
}

/// Ids are passed on to addons and into the database.
pub fn check_id(field: &str, id: &str) -> ApiResult<()> {
    if id.is_empty() || id.len() > MAX_ID_LEN || id.chars().any(char::is_control) {
        return Err(ApiError::validation("invalid id").field(
            field,
            format!("must be 1 to {MAX_ID_LEN} printable characters"),
        ));
    }
    Ok(())
}

/// Files of a title. Without the catalog, a title without a file is none.
pub async fn files(state: &AppState, viewer: &Viewer, id: &str) -> AppResult<Vec<LibraryFile>> {
    if let Some(file_id) = id.strip_prefix(LOCAL_PREFIX) {
        viewer.require_library()?;
        let file_id = file_id
            .parse()
            .map_err(|_| CoreError::NotFound("Title".to_owned()))?;
        let mut file = state.store.library_file(file_id).await?;
        if !viewer.may_read(&file) {
            return Err(CoreError::NotFound("Title".to_owned()).into());
        }
        // The address stays valid after a match; under it the file remains its own title.
        file.title_id = None;
        return Ok(vec![file]);
    }
    let mut files = Vec::new();
    if viewer.reads_library() {
        files = state.store.title_files(id).await?;
        files.retain(|f| viewer.may_read(f));
    }
    if files.is_empty() && !viewer.browses() {
        return Err(CoreError::NotFound("Title".to_owned()).into());
    }
    Ok(files)
}

/// Title data with what people added to a title of the library.
pub async fn detail(
    state: &AppState,
    kind: MediaKind,
    id: &str,
    files: &[LibraryFile],
) -> Result<TitleDetail, CoreError> {
    let mut detail = original(state, kind, id, files).await?;
    if !files.is_empty() {
        apply_to_detail(&mut detail, &state.store.title_extra(id).await?);
    }
    Ok(detail)
}

/// Title data of the addons, or made of the files if there is none.
pub async fn original(
    state: &AppState,
    kind: MediaKind,
    id: &str,
    files: &[LibraryFile],
) -> Result<TitleDetail, CoreError> {
    if is_local(id) {
        return library::detail(files).ok_or_else(|| CoreError::NotFound("Title".to_owned()));
    }
    match state.metadata.title(kind, id).await {
        Ok(detail) => Ok(detail),
        Err(err) => library::detail(files).ok_or(err),
    }
}

pub async fn load(
    state: &AppState,
    viewer: &Viewer,
    kind: MediaKind,
    id: &str,
) -> AppResult<LoadedTitle> {
    check_id("id", id)?;
    let files = files(state, viewer, id).await?;
    let detail = detail(state, kind, id, &files).await?;
    Ok(LoadedTitle { detail, files })
}
