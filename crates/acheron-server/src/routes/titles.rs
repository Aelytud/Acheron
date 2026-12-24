use std::collections::HashMap;

use acheron_core::access::LIBRARY_MANAGE;
use acheron_core::media::{Episode, MediaKind, TitleDetail};
use acheron_core::stream::StreamInfo;
use acheron_core::user::{Opinion, Progress};
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{SubsecRound as _, TimeDelta, Utc};
use futures_util::{StreamExt as _, TryStreamExt as _, stream};
use kronos_http::{ApiError, Json, Path, Query};
use serde::{Deserialize, Serialize};

use crate::access::Viewer;
use crate::domain::library;
use crate::domain::progress::{NextUp, next_up};
use crate::error::{AppResult, public_message};
use crate::state::AppState;
use crate::titles::{LoadedTitle, check_id, files, is_local, load};

/// Enough for the longest running series.
const MAX_VIDEOS: usize = 2000;
const PARALLEL_WRITES: usize = 8;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TitlePage {
    #[serde(flatten)]
    detail: TitleDetail,
    in_watchlist: bool,
    progress: Vec<Progress>,
    next: Option<NextUp>,
    library_video_ids: Vec<String>,
    /// `true` liked, `false` not for me.
    opinion: Option<bool>,
    /// The viewer may change name, texts and pictures.
    editable: bool,
}

pub async fn detail(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
) -> AppResult<Json<TitlePage>> {
    let LoadedTitle { detail, files } = load(&state, &viewer, kind, &id).await?;
    let (watchlist, opinions, progress) = tokio::join!(
        state.store.watchlist(viewer.id()),
        state.store.opinions(viewer.id()),
        state.store.title_progress(viewer.id(), &id),
    );
    let progress = progress?;
    let mut library_video_ids: Vec<_> = files
        .iter()
        .map(|f| library::video_id(f, &detail.episodes))
        .collect();
    library_video_ids.sort_unstable();
    library_video_ids.dedup();
    Ok(Json(TitlePage {
        opinion: opinions?.iter().find(|o| o.title_id == id).map(|o| o.liked),
        editable: !files.is_empty() && viewer.0.has_permission(LIBRARY_MANAGE),
        in_watchlist: watchlist?.iter().any(|entry| entry.title.id == id),
        next: next_up(
            detail.summary.kind,
            &id,
            &detail.episodes,
            &progress,
            Utc::now(),
        ),
        detail,
        progress,
        library_video_ids,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetOpinion {
    /// `None` takes the opinion back.
    liked: Option<bool>,
}

pub async fn set_opinion(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
    Json(body): Json<SetOpinion>,
) -> AppResult<StatusCode> {
    check_id("id", &id)?;
    if let Some(liked) = body.liked {
        let opinion = Opinion {
            title_id: id,
            kind,
            liked,
            updated_at: Utc::now(),
        };
        state.store.save_opinion(viewer.id(), &opinion).await?;
    } else {
        state.store.remove_opinion(viewer.id(), &id).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamsQuery {
    video_id: String,
}

#[derive(Debug, Serialize)]
pub struct Streams {
    items: Vec<StreamInfo>,
    errors: Vec<String>,
}

pub async fn streams(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
    Query(query): Query<StreamsQuery>,
) -> AppResult<Json<Streams>> {
    check_id("id", &id)?;
    check_id("videoId", &query.video_id)?;
    let owned = async {
        let files = files(&state, &viewer, &id).await?;
        let episodes = if files.is_empty() || kind == MediaKind::Movie {
            Vec::new()
        } else {
            crate::titles::detail(&state, kind, &id, &files)
                .await?
                .episodes
        };
        AppResult::Ok(library::files_of_video(&files, &query.video_id, &episodes))
    };
    let remote = async {
        if is_local(&id) {
            return (Vec::new(), Vec::new());
        }
        if !state.sources.is_configured() {
            let hint = "AIOStreams is not set up, only files of the library can be played";
            return (Vec::new(), vec![hint.to_owned()]);
        }
        match state.sources.streams(kind, &query.video_id).await {
            Ok(list) => (list.streams, list.errors),
            Err(err) => (Vec::new(), vec![public_message(&err)]),
        }
    };
    let (owned, (remote, errors)) = tokio::join!(owned, remote);
    let mut items: Vec<_> = owned?.iter().map(library::stream).collect();
    items.extend(remote.into_iter().map(|s| s.info));
    Ok(Json(Streams { items, errors }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Watched {
    video_ids: Vec<String>,
    watched: bool,
}

pub async fn set_watched(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
    Json(body): Json<Watched>,
) -> AppResult<StatusCode> {
    check_id("id", &id)?;
    if body.video_ids.is_empty() || body.video_ids.len() > MAX_VIDEOS {
        return Err(ApiError::validation("the list of videos is not valid")
            .field("videoIds", format!("must have 1 to {MAX_VIDEOS} entries"))
            .into());
    }
    for video in &body.video_ids {
        check_id("videoIds", video)?;
    }
    let user = viewer.id();
    let store = &state.store;
    if !body.watched {
        let id = &id;
        stream::iter(body.video_ids)
            .map(|video| async move { store.delete_progress(user, id, Some(&video)).await })
            .buffer_unordered(PARALLEL_WRITES)
            .try_collect::<()>()
            .await?;
        return Ok(StatusCode::NO_CONTENT);
    }

    let detail = load(&state, &viewer, kind, &id).await?.detail;
    let earlier = store.title_progress(user, &id).await?;
    let entries = watched_entries(&detail, &id, &body.video_ids, &earlier)?;
    stream::iter(entries)
        .map(|entry| async move { store.save_progress(user, &entry).await })
        .buffer_unordered(PARALLEL_WRITES)
        .try_collect::<()>()
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn watched_entries(
    detail: &TitleDetail,
    title_id: &str,
    video_ids: &[String],
    earlier: &[Progress],
) -> Result<Vec<Progress>, ApiError> {
    let episodes: HashMap<&str, &Episode> = detail
        .episodes
        .iter()
        .map(|e| (e.video_id.as_str(), e))
        .collect();
    let mut videos = Vec::with_capacity(video_ids.len());
    for video in video_ids {
        let episode = episodes.get(video.as_str()).copied();
        if episode.is_none() && video != title_id {
            return Err(ApiError::validation("a video does not belong to the title")
                .field("videoIds", "unknown video"));
        }
        videos.push((video, episode));
    }
    videos.sort_by_key(|(_, e)| e.map(|e| (e.season, e.episode)));
    videos.dedup_by_key(|(video, _)| *video);

    // Different times keep the order of the episodes in the history, and its cursor exact.
    let mut at = Utc::now().trunc_subsecs(6)
        - TimeDelta::microseconds(i64::try_from(videos.len()).unwrap_or_default());
    Ok(videos
        .into_iter()
        .map(|(video, episode)| {
            at += TimeDelta::microseconds(1);
            let known = earlier.iter().find(|p| p.video_id == *video);
            let duration_secs = known.map_or(0.0, |p| p.duration_secs);
            Progress {
                title_id: title_id.to_owned(),
                kind: detail.summary.kind,
                video_id: video.clone(),
                season: episode.map(|e| e.season),
                episode: episode.map(|e| e.episode),
                name: detail.summary.name.clone(),
                episode_name: episode.map(|e| e.name.clone()),
                poster: detail.summary.poster.clone(),
                background: detail.summary.background.clone(),
                position_secs: duration_secs,
                duration_secs,
                watched: true,
                binge_group: known.and_then(|p| p.binge_group.clone()),
                updated_at: at,
            }
        })
        .collect())
}
