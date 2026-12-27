use acheron_core::media::MediaKind;
use acheron_core::user::WatchlistEntry;
use axum::extract::State;
use axum::http::StatusCode;
use kronos_http::{Json, Path};

use super::Items;
use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::{check_id, load};

pub async fn list(
    viewer: Viewer,
    State(state): State<AppState>,
) -> AppResult<Json<Items<WatchlistEntry>>> {
    let mut items = state.store.watchlist(viewer.id()).await?;
    let seen = viewer.seen(&state).await?;
    items.retain(|entry| seen.has(&entry.title.id));
    Ok(Json(Items { items }))
}

pub async fn add(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
) -> AppResult<Json<WatchlistEntry>> {
    let title = load(&state, &viewer, kind, &id).await?.detail.summary;
    let entry = state.store.add_to_watchlist(viewer.id(), &title).await?;
    Ok(Json(entry))
}

pub async fn remove(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((_, id)): Path<(MediaKind, String)>,
) -> AppResult<StatusCode> {
    check_id("id", &id)?;
    state.store.remove_from_watchlist(viewer.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
