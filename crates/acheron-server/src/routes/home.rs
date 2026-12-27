use std::collections::{HashMap, HashSet};
use std::time::Duration;

use acheron_core::access::WATCH;
use acheron_core::media::{CatalogInfo, CatalogQuery, LOCAL_PREFIX, MediaKind, TitleSummary};
use acheron_core::user::Progress;
use acheron_core::{CoreError, CoreResult};
use axum::extract::State;
use axum::http::StatusCode;
use chrono::Utc;
use futures_util::future::join_all;
use kronos_http::{Json, Path};
use serde::Serialize;

use crate::access::{Seen, Viewer};
use crate::domain::extras::Extras;
use crate::domain::home::{self, HomeRow};
use crate::domain::library;
use crate::domain::progress::{Continue, continue_series, is_resumable, upcoming};
use crate::error::AppResult;
use crate::recommend::pool::Catalogue;
use crate::recommend::{self, Shelf, Shelves, Signal};
use crate::state::AppState;
use crate::titles::check_id;

/// A slow addon costs its row, not the page.
const LOAD_TIMEOUT: Duration = Duration::from_secs(6);
const RECENT_TITLES: u32 = 30;
const ROW_LEN: usize = 20;
const MAX_CATALOGS: usize = 12;
/// Entries that say something about the taste.
const HISTORY: u32 = 1500;
/// Watched titles outside the pool that are looked up for their genres and people.
const LOOKUPS: usize = 24;
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);
const PERSONAL_HEROES: usize = 4;
const LONG_ROW: usize = 120;

#[derive(Debug, Serialize)]
pub struct Home {
    heroes: Vec<TitleSummary>,
    rows: Vec<HomeRow>,
}

pub async fn home(viewer: Viewer, State(state): State<AppState>) -> Json<Home> {
    let (progress, watchlist, library, catalogs, (shelves, best)) = tokio::join!(
        continue_watching(&state, &viewer),
        watchlist(&state, &viewer),
        library_titles(&state, &viewer),
        catalog_rows(&state, &viewer),
        shelves(&state, &viewer),
    );
    let own = vec![
        HomeRow::progress("continue", "Continue watching", progress),
        HomeRow::posters("watchlist", "My watchlist", watchlist),
        HomeRow::posters("library", "Recently added to the library", library),
    ];
    let heroes = home::banner(best, home::heroes(&catalogs));
    let rows = home::arrange(own, shelves, catalogs);
    Json(Home { heroes, rows })
}

pub async fn row(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<HomeRow>> {
    viewer.require(WATCH)?;
    let pool = state.pool.current();
    let (signals, others) = signals(&state, viewer.id(), &pool).await;
    let shelf = Shelves::new(&pool, &signals, &others, viewer.id(), Utc::now())
        .row(&id, LONG_ROW)
        .ok_or_else(|| CoreError::NotFound("Row".to_owned()))?;
    Ok(Json(HomeRow::shelf(shelf)))
}

/// Recommended rows and titles for the banner.
async fn shelves(state: &AppState, viewer: &Viewer) -> (Vec<Shelf>, Vec<TitleSummary>) {
    let pool = state.pool.current();
    if pool.titles.is_empty() || !viewer.browses() {
        return (Vec::new(), Vec::new());
    }
    let (signals, others) = signals(state, viewer.id(), &pool).await;
    let user = viewer.id().to_owned();
    // Some thousand titles against a taste: a few milliseconds of pure computing.
    tokio::task::spawn_blocking(move || {
        let shelves = Shelves::new(&pool, &signals, &others, &user, Utc::now());
        (shelves.rows(), shelves.best(PERSONAL_HEROES))
    })
    .await
    .unwrap_or_default()
}

/// What the person did, and the titles of it that the pool does not have.
pub(super) async fn signals(
    state: &AppState,
    user: &str,
    pool: &Catalogue,
) -> (Vec<Signal>, HashMap<String, TitleSummary>) {
    let store = &state.store;
    let (history, recent, watchlist, opinions) = tokio::join!(
        store.history(user, None, HISTORY),
        store.recent_progress(user, HISTORY),
        store.watchlist(user),
        store.opinions(user),
    );
    let recent = or_empty(recent, "recommendations");
    let visible: HashSet<_> = recent.into_iter().map(|p| p.title_id).collect();
    let signals = recommend::signals(
        &or_empty(history, "recommendations"),
        &visible,
        &or_empty(watchlist, "recommendations"),
        &or_empty(opinions, "recommendations"),
        Utc::now(),
    );
    let unknown = signals
        .iter()
        .filter(|s| pool.get(&s.title_id).is_none() && !s.title_id.starts_with(LOCAL_PREFIX))
        .take(LOOKUPS);
    let found = join_all(unknown.map(|s| async {
        let title = tokio::time::timeout(LOOKUP_TIMEOUT, state.metadata.title(s.kind, &s.title_id));
        Some((s.title_id.clone(), title.await.ok()?.ok()?.summary))
    }))
    .await;
    (signals, found.into_iter().flatten().collect())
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
pub(super) fn or_empty<T>(result: CoreResult<Vec<T>>, row: &str) -> Vec<T> {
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

/// Nothing of the person's lists rather than something they may no longer see.
async fn seen(state: &AppState, viewer: &Viewer, row: &str) -> Option<Seen> {
    viewer
        .seen(state)
        .await
        .inspect_err(|err| tracing::warn!(row, error = %err, "row of the home page left out"))
        .ok()
}

async fn continue_watching(state: &AppState, viewer: &Viewer) -> Vec<Progress> {
    let Some(seen) = seen(state, viewer, "continue").await else {
        return Vec::new();
    };
    let recent = or_empty(
        state
            .store
            .recent_progress(viewer.id(), RECENT_TITLES)
            .await,
        "continue",
    );
    join_all(
        recent
            .into_iter()
            .filter(|latest| seen.has(&latest.title_id))
            .map(|latest| continue_title(state, viewer.id(), latest)),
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

async fn watchlist(state: &AppState, viewer: &Viewer) -> Vec<TitleSummary> {
    let Some(seen) = seen(state, viewer, "watchlist").await else {
        return Vec::new();
    };
    or_empty(state.store.watchlist(viewer.id()).await, "watchlist")
        .into_iter()
        .map(|entry| entry.title)
        .filter(|title| seen.has(&title.id))
        .take(ROW_LEN)
        .collect()
}

async fn library_titles(state: &AppState, viewer: &Viewer) -> Vec<TitleSummary> {
    if !viewer.reads_library() {
        return Vec::new();
    }
    let files = or_empty(viewer.library(state).await, "library");
    let mut titles = library::recent_titles(&files);
    titles.truncate(ROW_LEN);
    Extras::new(or_empty(state.store.title_extras().await, "library")).apply(&mut titles);
    titles
}

async fn catalog_rows(state: &AppState, viewer: &Viewer) -> Vec<HomeRow> {
    if !viewer.browses() {
        return Vec::new();
    }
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
