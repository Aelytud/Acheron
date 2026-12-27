//! Names, texts and pictures people give to the titles of the library.

use acheron_core::CoreError;
use acheron_core::access::{LIBRARY_MANAGE, LIBRARY_READ};
use acheron_core::media::{
    Focus, ImageInfo, ImageSlot, MediaKind, PICTURE_REVISION, TitleDetail, TitleEdit, TitleExtra,
    TitleImage,
};
use acheron_core::playback::{Frame, Shot};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use kronos_http::{ApiError, Json, Path, Query};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::access::Viewer;
use crate::domain::extras::{check, picture_type};
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::{check_id, files, original};

/// The address changes with the picture.
const FOREVER: &str = "private, max-age=31536000, immutable";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTitle {
    /// What catalog and file names say, without the edit.
    original: TitleDetail,
    edit: TitleEdit,
    poster: PictureState,
    background: PictureState,
    files: Vec<TitleFile>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum PictureState {
    /// The one of the catalog, or none.
    Original,
    /// Taken out of the video by a scan.
    Automatic,
    Chosen,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TitleFile {
    id: Uuid,
    name: String,
    duration_secs: Option<f64>,
}

fn picture_state(images: &[ImageInfo], slot: ImageSlot, has_original: bool) -> PictureState {
    match images.iter().find(|i| i.slot == slot) {
        Some(image) if !image.automatic => PictureState::Chosen,
        Some(_) if !has_original => PictureState::Automatic,
        _ => PictureState::Original,
    }
}

/// Only what is in the library can be changed; catalogs belong to others.
async fn owned(state: &AppState, viewer: &Viewer, id: &str) -> AppResult<Vec<TitleFile>> {
    check_id("id", id)?;
    viewer.require(LIBRARY_MANAGE)?;
    let files = files(state, viewer, id).await?;
    if files.is_empty() {
        return Err(CoreError::NotFound("Title of the library".to_owned()).into());
    }
    Ok(files
        .into_iter()
        .map(|f| TitleFile {
            id: f.id,
            name: f.path.rsplit('/').next().unwrap_or_default().to_owned(),
            duration_secs: f.duration_secs,
        })
        .collect())
}

pub async fn title(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
) -> AppResult<Json<LibraryTitle>> {
    let list = owned(&state, &viewer, &id).await?;
    let original = original(&state, kind, &id, &files(&state, &viewer, &id).await?).await?;
    let TitleExtra { edit, images, .. } = state.store.title_extra(&id).await?;
    Ok(Json(LibraryTitle {
        poster: picture_state(
            &images,
            ImageSlot::Poster,
            original.summary.poster.is_some(),
        ),
        background: picture_state(
            &images,
            ImageSlot::Background,
            original.summary.background.is_some(),
        ),
        original,
        edit,
        files: list,
    }))
}

pub async fn save(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((_, id)): Path<(MediaKind, String)>,
    Json(edit): Json<TitleEdit>,
) -> AppResult<StatusCode> {
    owned(&state, &viewer, &id).await?;
    let edit = check(edit).map_err(|(field, message)| {
        ApiError::validation("the details are not valid").field(field, message)
    })?;
    state.store.save_title_edit(&id, &edit).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn chosen(content_type: &str, bytes: Vec<u8>, focus: Option<Focus>) -> TitleImage {
    TitleImage {
        content_type: content_type.to_owned(),
        bytes,
        automatic: false,
        focus,
        revision: PICTURE_REVISION,
        updated_at: Utc::now(),
    }
}

pub async fn upload(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((_, id, slot)): Path<(MediaKind, String, ImageSlot)>,
    body: Bytes,
) -> AppResult<StatusCode> {
    owned(&state, &viewer, &id).await?;
    let content_type = picture_type(&body)
        .ok_or_else(|| ApiError::validation("the picture must be a JPEG, PNG or WebP"))?;
    let image = chosen(content_type, body.to_vec(), None);
    state.store.save_title_image(&id, slot, &image).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TakeFrame {
    file_id: Uuid,
    at_secs: f64,
}

pub async fn take(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((_, id, slot)): Path<(MediaKind, String, ImageSlot)>,
    Json(body): Json<TakeFrame>,
) -> AppResult<StatusCode> {
    let files = owned(&state, &viewer, &id).await?;
    if !files.iter().any(|f| f.id == body.file_id) {
        return Err(CoreError::NotFound("File".to_owned()).into());
    }
    let picture = picture(&state, body.file_id, body.at_secs, slot).await?;
    let image = chosen("image/jpeg", picture.bytes, Some(picture.focus));
    state.store.save_title_image(&id, slot, &image).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reset(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((_, id, slot)): Path<(MediaKind, String, ImageSlot)>,
) -> AppResult<StatusCode> {
    owned(&state, &viewer, &id).await?;
    state.store.remove_title_image(&id, slot).await?;
    // Without a picture of a catalog the next scan would take one; nobody wants to wait for it.
    state.library.look_for_pictures();
    Ok(StatusCode::NO_CONTENT)
}

async fn picture(state: &AppState, file: Uuid, at_secs: f64, slot: ImageSlot) -> AppResult<Frame> {
    let file = state.store.library_file(file).await?;
    let end = file.duration_secs.unwrap_or(f64::MAX);
    if !at_secs.is_finite() || at_secs < 0.0 || at_secs > end {
        return Err(ApiError::validation("the time is not in the video").into());
    }
    let input = state.library.resolve(&file).await?;
    let key = (file.id, file.modified_at);
    let canvas = match state.canvases.get(&key) {
        Some(canvas) => canvas,
        None => state.canvases.keep(key, state.player.canvas(&input).await?),
    };
    let shot = Shot {
        at_secs,
        keyframe: false,
        focus: None,
    };
    Ok(state
        .player
        .frame(&input, &canvas, shot, slot.into())
        .await?)
}

#[derive(Debug, Deserialize)]
pub struct FrameQuery {
    at: f64,
    slot: ImageSlot,
}

/// Preview while choosing a picture.
pub async fn frame(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(query): Query<FrameQuery>,
) -> AppResult<Response> {
    viewer.require(LIBRARY_MANAGE)?;
    let picture = picture(&state, id, query.at, query.slot).await?;
    let headers = [
        (CONTENT_TYPE, "image/jpeg"),
        (CACHE_CONTROL, "private, max-age=600"),
    ];
    Ok((headers, picture.bytes).into_response())
}

pub async fn image(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((_, id, slot)): Path<(MediaKind, String, ImageSlot)>,
) -> AppResult<Response> {
    viewer.require_library()?;
    check_id("id", &id)?;
    if !viewer.0.has_permission(LIBRARY_READ) && files(&state, &viewer, &id).await?.is_empty() {
        return Err(CoreError::NotFound("Picture".to_owned()).into());
    }
    let image = state.store.title_image(&id, slot).await?;
    let headers = [
        (CONTENT_TYPE, image.content_type),
        (CACHE_CONTROL, FOREVER.to_owned()),
    ];
    Ok((headers, image.bytes).into_response())
}

/// Picture of a scene; its place is the one in the list of the title page.
pub async fn scene(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((id, place)): Path<(Uuid, u16)>,
) -> AppResult<Response> {
    viewer.require_library()?;
    if !viewer.may_read(&state.store.library_file(id).await?) {
        return Err(CoreError::NotFound("Picture".to_owned()).into());
    }
    let picture = state.store.scene_picture(id, place).await?;
    let headers = [(CONTENT_TYPE, "image/jpeg"), (CACHE_CONTROL, FOREVER)];
    Ok((headers, picture).into_response())
}
