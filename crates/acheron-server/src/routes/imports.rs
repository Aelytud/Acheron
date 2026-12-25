//! Takes over what a person watched in another app. The browser reads the other app and sends one
//! title at a time; names, pictures and episodes come from the catalog, never from the request.

use std::collections::HashMap;

use acheron_core::media::MediaKind;
use acheron_core::user::Progress;
use axum::extract::State;
use chrono::{DateTime, SubsecRound, TimeDelta, Utc};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use kronos_http::{ApiError, Json, Path};
use serde::{Deserialize, Serialize};

use super::playback::check_secs;
use super::titles::{MAX_VIDEOS, PARALLEL_WRITES};
use crate::access::Viewer;
use crate::error::AppResult;
use crate::state::AppState;
use crate::titles::{check_id, load};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportTitle {
    #[serde(default)]
    watchlist: bool,
    #[serde(default)]
    videos: Vec<ImportVideo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportVideo {
    video_id: String,
    #[serde(default)]
    position_secs: f64,
    #[serde(default)]
    duration_secs: f64,
    #[serde(default)]
    watched: bool,
    /// When it was watched there.
    at: DateTime<Utc>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    saved: usize,
    /// Already known here, and newer or further.
    kept: usize,
    /// Videos the catalog does not have.
    unknown: usize,
}

/// What is known here stays if it is newer, and nothing watched becomes unwatched.
fn stays(known: &Progress, new: &ImportVideo) -> bool {
    (known.watched && !new.watched) || known.updated_at >= new.at
}

pub async fn title(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
    Json(mut body): Json<ImportTitle>,
) -> AppResult<Json<Imported>> {
    check_id("id", &id)?;
    if body.videos.len() > MAX_VIDEOS {
        return Err(ApiError::validation("the list of videos is not valid")
            .field("videos", format!("must have at most {MAX_VIDEOS} entries"))
            .into());
    }
    for video in &body.videos {
        check_id("videoId", &video.video_id)?;
        check_secs("positionSecs", video.position_secs)?;
        check_secs("durationSecs", video.duration_secs)?;
    }

    let user = viewer.id();
    let store = &state.store;
    let detail = load(&state, &viewer, kind, &id).await?.detail;
    let known: HashMap<String, Progress> = store
        .title_progress(user, &id)
        .await?
        .into_iter()
        .map(|p| (p.video_id.clone(), p))
        .collect();
    let episodes: HashMap<_, _> = detail
        .episodes
        .iter()
        .map(|e| (e.video_id.as_str(), e))
        .collect();

    let place = |v: &ImportVideo| {
        episodes
            .get(v.video_id.as_str())
            .map(|e| (e.season, e.episode))
    };
    body.videos.sort_by_key(|v| (v.at, place(v)));
    let now = Utc::now().trunc_subsecs(6);
    let count = body.videos.len();
    let mut result = Imported::default();
    let mut entries: HashMap<String, Progress> = HashMap::new();
    for (index, video) in body.videos.into_iter().enumerate() {
        let episode = episodes.get(video.video_id.as_str()).copied();
        if episode.is_none() && (kind != MediaKind::Movie || video.video_id != id) {
            result.unknown += 1;
            continue;
        }
        if known.get(&video.video_id).is_some_and(|k| stays(k, &video)) {
            result.kept += 1;
            continue;
        }
        let watched =
            video.watched || Progress::is_finished(video.position_secs, video.duration_secs);
        // Videos of the same moment keep their order, and nothing lies in the future.
        let back = i64::try_from(count - index).unwrap_or_default();
        let at = video.at.trunc_subsecs(6).min(now) - TimeDelta::microseconds(back);
        entries.insert(
            video.video_id.clone(),
            Progress {
                title_id: id.clone(),
                kind: detail.summary.kind,
                video_id: video.video_id,
                season: episode.map(|e| e.season),
                episode: episode.map(|e| e.episode),
                name: detail.summary.name.clone(),
                episode_name: episode.map(|e| e.name.clone()),
                poster: detail.summary.poster.clone(),
                background: detail.summary.background.clone(),
                position_secs: if watched {
                    video.duration_secs
                } else {
                    video.position_secs
                },
                duration_secs: video.duration_secs,
                watched,
                binge_group: None,
                updated_at: at,
            },
        );
    }
    result.saved = entries.len();
    stream::iter(entries.into_values())
        .map(|entry| async move { store.save_progress(user, &entry).await })
        .buffer_unordered(PARALLEL_WRITES)
        .try_collect::<()>()
        .await?;
    if body.watchlist {
        store.add_to_watchlist(user, &detail.summary).await?;
    }
    Ok(Json(result))
}
