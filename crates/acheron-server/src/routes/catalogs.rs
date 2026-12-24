use acheron_core::media::{CatalogInfo, CatalogPage, CatalogQuery, TitleSummary};
use axum::extract::State;
use kronos_http::{ApiError, Json, Path, Query};
use serde::Deserialize;

use super::Items;
use crate::access::Viewer;
use crate::domain::library;
use crate::error::AppResult;
use crate::state::AppState;

const MAX_QUERY_LEN: usize = 100;
const MAX_CATALOG_ID_LEN: usize = 500;
const MAX_SKIP: u32 = 100_000;

pub async fn list(_: Viewer, State(state): State<AppState>) -> AppResult<Json<Items<CatalogInfo>>> {
    let items = state.metadata.catalogs().await?;
    Ok(Json(Items { items }))
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    genre: Option<String>,
    #[serde(default)]
    skip: u32,
}

pub async fn page(
    _: Viewer,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<PageQuery>,
) -> AppResult<Json<CatalogPage>> {
    let genre = query.genre.filter(|g| !g.is_empty());
    if id.len() > MAX_CATALOG_ID_LEN
        || query.skip > MAX_SKIP
        || genre.as_ref().is_some_and(|g| g.len() > MAX_QUERY_LEN)
    {
        return Err(ApiError::validation("the catalog, genre or skip is out of range").into());
    }
    let query = CatalogQuery {
        genre,
        skip: query.skip,
    };
    Ok(Json(state.metadata.catalog(&id, &query).await?))
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    q: String,
}

pub async fn search(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> AppResult<Json<Items<TitleSummary>>> {
    let q = query.q.trim();
    if q.is_empty() || q.chars().count() > MAX_QUERY_LEN {
        return Err(ApiError::validation("the search text is not valid")
            .field("q", format!("must be 1 to {MAX_QUERY_LEN} characters"))
            .into());
    }
    let owned = async {
        if viewer.reads_library() {
            state.store.library_files().await
        } else {
            Ok(Vec::new())
        }
    };
    let (files, found) = tokio::join!(owned, state.metadata.search(q));
    let owned = library::search(&files?, q);
    let mut found = match found {
        Ok(found) => found,
        Err(err) if owned.is_empty() => return Err(err.into()),
        Err(_) => Vec::new(),
    };
    let mut items = Vec::with_capacity(owned.len() + found.len());
    for title in owned {
        // The addon knows more about the title than the file does.
        let known = found.iter().position(|t| t.id == title.id);
        items.push(known.map_or(title, |i| found.remove(i)));
    }
    items.append(&mut found);
    Ok(Json(Items { items }))
}
