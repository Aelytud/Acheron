use std::time::Duration;

use acheron_core::media::{CatalogInfo, CatalogQuery, LOCAL_PREFIX, MediaKind, TitleSummary};
use acheron_core::user::Progress;
use acheron_core::{CoreError, CoreResult};
use axum::extract::State;
use axum::http::StatusCode;
use chrono::Utc;
use futures_util::future::join_all;
use kronos_http::{Json, Path};
use serde::Serialize;

use crate::access::Viewer;
use crate::domain::home::{self, HomeRow};
use crate::domain::library;
use crate::domain::progress::{Continue, continue_series, is_resumable, upcoming};
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::check_id;

/// A slow addon costs its row, not the page.
const LOAD_TIMEOUT: Duration = Duration::from_secs(6);
const RECENT_TITLES: u32 = 30;
const ROW_LEN: usize = 20;
const MAX_CATALOGS: usize = 12;

#[derive(Debug, Serialize)]
pub struct Home {
    hero: Option<TitleSummary>,
    rows: Vec<HomeRow>,
}

pub async fn home(viewer: Viewer, State(state): State<AppState>) -> Json<Home> {
    let (progress, watchlist, library, catalogs) = tokio::join!(
        continue_watching(&state, viewer.id()),
        watchlist(&state, viewer.id()),
        library_titles(&state, &viewer),
        catalog_rows(&state),
    );
    let today = Utc::now().date_naive();
    let hero = catalogs
        .iter()
        .find_map(|row| home::hero(&row.items, today));
    let mut rows = vec![
        HomeRow::progress("continue", "Continue watching", progress),
        HomeRow::posters("watchlist", "My watchlist", watchlist),
        HomeRow::posters("library", "Recently added to the library", library),
    ];
    rows.extend(catalogs);
    rows.retain(|row| !row.is_empty());
    Json(Home { hero, rows })
}

/// Watched marks, the history and the place in the title stay.
pub async fn hide(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(title_id): Path<String>,
) -> AppResult<StatusCode> {
    check_id("titleId", &title_id)?;
    state
        .store
        .hide_from_continue(viewer.id(), &title_id, Utc::now())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Empty instead of an error: the other rows are still worth showing.
fn or_empty<T>(result: CoreResult<Vec<T>>, row: &str) -> Vec<T> {
    result.unwrap_or_else(|err| {
        tracing::warn!(row, error = %err, "row of the home page left out");
        Vec::new()
    })
}

async fn in_time<T>(load: impl Future<Output = CoreResult<T>>) -> CoreResult<T> {
    tokio::time::timeout(LOAD_TIMEOUT, load)
        .await
        .unwrap_or_else(|_| Err(CoreError::Upstream("no answer in time".to_owned())))
}

async fn continue_watching(state: &AppState, user: &str) -> Vec<Progress> {
    let recent = or_empty(
        state.store.recent_progress(user, RECENT_TITLES).await,
        "continue",
    );
    join_all(
        recent
            .into_iter()
            .map(|latest| continue_title(state, user, latest)),
    )
    .await
    .into_iter()
    .flatten()
    .take(ROW_LEN)
    .collect()
}

async fn continue_title(state: &AppState, user: &str, latest: Progress) -> Option<Progress> {
    if is_resumable(&latest) {
        return Some(latest);
    }
    if latest.kind == MediaKind::Movie || latest.title_id.starts_with(LOCAL_PREFIX) {
        return None;
    }
    let (entries, detail) = tokio::join!(
        state.store.title_progress(user, &latest.title_id),
        in_time(state.metadata.title(latest.kind, &latest.title_id)),
    );
    let entries = or_empty(entries, "continue");
    let episodes = detail.map_or_default(|d| d.episodes);
    match continue_series(&episodes, &entries, Utc::now())? {
        Continue::Resume(entry) => Some(entry.clone()),
        Continue::Next { episode, after } => Some(upcoming(episode, after)),
    }
}

async fn watchlist(state: &AppState, user: &str) -> Vec<TitleSummary> {
    or_empty(state.store.watchlist(user).await, "watchlist")
        .into_iter()
        .map(|entry| entry.title)
        .take(ROW_LEN)
        .collect()
}

async fn library_titles(state: &AppState, viewer: &Viewer) -> Vec<TitleSummary> {
    if !viewer.reads_library() {
        return Vec::new();
    }
    let files = or_empty(state.store.library_files().await, "library");
    let mut titles = library::recent_titles(&files);
    titles.truncate(ROW_LEN);
    titles
}

async fn catalog_rows(state: &AppState) -> Vec<HomeRow> {
    let catalogs = or_empty(in_time(state.metadata.catalogs()).await, "catalogs");
    let browsable: Vec<_> = catalogs
        .into_iter()
        .filter(|c| !c.genre_required)
        .take(MAX_CATALOGS)
        .collect();
    join_all(browsable.iter().map(|info| catalog_row(state, info))).await
}

async fn catalog_row(state: &AppState, info: &CatalogInfo) -> HomeRow {
    let query = CatalogQuery::default();
    let page = in_time(state.metadata.catalog(&info.id, &query)).await;
    let mut items = or_empty(page.map(|p| p.items), &info.name);
    items.truncate(ROW_LEN);
    HomeRow::catalog(info, items)
}
