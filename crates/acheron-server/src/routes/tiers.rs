//! What a person has seen, and their tier list of it.

use std::collections::{HashMap, HashSet};

use acheron_core::user::{SeenTitle, Tier, TierTitle};
use axum::extract::State;
use axum::http::StatusCode;
use kronos_http::{ApiError, Json, Path};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Items;
use super::people::name_of;
use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;

const MAX_TITLES: usize = 2000;

#[derive(Debug, Serialize)]
pub struct Tiers {
    titles: Vec<TierTitle>,
    /// Id of the link, while the list is shared.
    share: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct SharedTiers {
    name: String,
    titles: Vec<TierTitle>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveTiers {
    titles: Vec<Placed>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placed {
    id: String,
    tier: Tier,
}

pub async fn seen(
    viewer: Viewer,
    State(state): State<AppState>,
) -> AppResult<Json<Items<SeenTitle>>> {
    let mut items = state.store.seen_titles(viewer.id()).await?;
    let open = viewer.seen(&state).await?;
    items.retain(|s| open.has(&s.latest.title_id));
    Ok(Json(Items { items }))
}

pub async fn get(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<Tiers>> {
    let mut list = state.store.tier_list(viewer.id()).await?;
    let open = viewer.seen(&state).await?;
    list.titles.retain(|t| open.has(&t.id));
    Ok(Json(Tiers {
        titles: list.titles,
        share: list.share,
    }))
}

/// Names and pictures come from what the person has played or placed before, never from the
/// request: others look at the list.
pub async fn save(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<SaveTiers>,
) -> AppResult<StatusCode> {
    if body.titles.len() > MAX_TITLES {
        return Err(ApiError::validation("the list is too long")
            .field("titles", format!("must be at most {MAX_TITLES}"))
            .into());
    }
    let mut known: HashMap<String, TierTitle> = HashMap::new();
    for old in state.store.tier_list(viewer.id()).await?.titles {
        known.insert(old.id.clone(), old);
    }
    for SeenTitle { latest, .. } in state.store.seen_titles(viewer.id()).await? {
        let title = TierTitle {
            id: latest.title_id,
            kind: latest.kind,
            name: latest.name,
            poster: latest.poster,
            tier: Tier::S,
        };
        known.insert(title.id.clone(), title);
    }
    let mut placed = HashSet::new();
    let mut titles = Vec::with_capacity(body.titles.len());
    for Placed { id, tier } in body.titles {
        let title = known.get(&id).filter(|_| placed.insert(id.clone()));
        let Some(title) = title else {
            return Err(
                ApiError::validation("a title was never played or is there twice")
                    .field("titles", id)
                    .into(),
            );
        };
        titles.push(TierTitle {
            tier,
            ..title.clone()
        });
    }
    state.store.save_tiers(viewer.id(), &titles).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn share(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<Tiers>> {
    let list = state.store.tier_list(viewer.id()).await?;
    let share = list.share.unwrap_or_else(Uuid::new_v4);
    let name = name_of(&viewer, &state).await?;
    state
        .store
        .share_tiers(viewer.id(), Some(share), &name)
        .await?;
    get(viewer, State(state)).await
}

pub async fn unshare(viewer: Viewer, State(state): State<AppState>) -> AppResult<StatusCode> {
    state.store.share_tiers(viewer.id(), None, "").await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Whoever is signed in and has the link. The list may name titles they cannot open themselves.
pub async fn shared(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<SharedTiers>> {
    let list = state.store.shared_tiers(id).await?;
    Ok(Json(SharedTiers {
        name: list.owner_name,
        titles: list.titles,
    }))
}
