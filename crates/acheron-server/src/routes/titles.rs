use std::collections::HashMap;

use acheron_core::access::LIBRARY_MANAGE;
use acheron_core::media::{
    Episode, FileScenes, LibraryFile, MediaKind, Scene, TitleDetail, TitleSummary,
};
use acheron_core::stream::StreamInfo;
use acheron_core::user::{Opinion, Progress};
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, SubsecRound as _, TimeDelta, Utc};
use futures_util::{StreamExt as _, TryStreamExt as _, stream};
use kronos_http::{ApiError, Json, Path, Query};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::home::{or_empty, signals};
use crate::access::Viewer;
use crate::domain::extras::Extras;
use crate::domain::home::HomeRow;
use crate::domain::library;
use crate::domain::progress::{NextUp, next_up};
use crate::error::{AppResult, public_message};
use crate::recommend::Shelves;
use crate::state::AppState;
use crate::titles::{LoadedTitle, check_id, files, is_local, load};

/// Enough for the longest running series.
pub(super) const MAX_VIDEOS: usize = 2000;
pub(super) const PARALLEL_WRITES: usize = 8;
const LIBRARY_ROW: usize = 20;

/// A file of the title, for everybody who may see the library.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct TitleVideo {
    id: Uuid,
    video_id: String,
    name: String,
    folder: String,
    size_bytes: u64,
    duration_secs: Option<f64>,
    resolution: Option<String>,
    video_codec: Option<String>,
    audio_languages: Vec<String>,
    /// Last change of the file, for own videos about the day they were made.
    modified_at: DateTime<Utc>,
    added_at: DateTime<Utc>,
    scenes: Vec<ScenePicture>,
}

#[derive(Debug, Serialize)]
struct ScenePicture {
    #[serde(flatten)]
    scene: Scene,
    picture: String,
}

fn video(file: &LibraryFile, episodes: &[Episode], scenes: &[FileScenes]) -> TitleVideo {
    let found = scenes.iter().find(|s| s.file_id == file.id);
    let pictures = found.into_iter().flat_map(|found| {
        let version = found.modified_at.timestamp_micros();
        found.scenes.iter().enumerate().map(move |(n, scene)| {
            // The number of scenes tells an older search of the same file apart.
            let count = found.scenes.len();
            ScenePicture {
                scene: scene.clone(),
                picture: format!(
                    "/api/v1/library/files/{}/scenes/{n}?v={version}-{count}",
                    found.file_id
                ),
            }
        })
    });
    TitleVideo {
        id: file.id,
        video_id: library::video_id(file, episodes),
        name: file.path.rsplit('/').next().unwrap_or_default().to_owned(),
        folder: file.folder.clone(),
        size_bytes: file.size_bytes,
        duration_secs: file.duration_secs,
        resolution: file.resolution.clone(),
        video_codec: file.video_codec.clone(),
        audio_languages: file.audio_languages.clone(),
        modified_at: file.modified_at,
        added_at: file.added_at,
        scenes: pictures.collect(),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TitlePage {
    #[serde(flatten)]
    detail: TitleDetail,
    in_watchlist: bool,
    progress: Vec<Progress>,
    next: Option<NextUp>,
    library_video_ids: Vec<String>,
    files: Vec<TitleVideo>,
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
    let ids: Vec<_> = files.iter().map(|f| f.id).collect();
    let (watchlist, opinions, progress, scenes) = tokio::join!(
        state.store.watchlist(viewer.id()),
        state.store.opinions(viewer.id()),
        state.store.title_progress(viewer.id(), &id),
        state.store.scenes(&ids),
    );
    let scenes = scenes?;
    let progress = progress?;
    let mut library_video_ids: Vec<_> = files
        .iter()
        .map(|f| library::video_id(f, &detail.episodes))
        .collect();
    library_video_ids.sort_unstable();
    library_video_ids.dedup();
    Ok(Json(TitlePage {
        files: files
            .iter()
            .map(|f| video(f, &detail.episodes, &scenes))
            .collect(),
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

#[derive(Debug, Serialize)]
pub struct Related {
    rows: Vec<HomeRow>,
}

/// What to go on with below a title. Everything comes from the titles already in memory and from
/// the library; no addon is asked.
pub async fn related(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, id)): Path<(MediaKind, String)>,
) -> AppResult<Json<Related>> {
    let LoadedTitle { detail, files } = load(&state, &viewer, kind, &id).await?;
    let mut title = detail.summary;
    // What a person added counts like what the catalog says.
    for (names, added) in [
        (&mut title.traits.cast, detail.cast),
        (&mut title.traits.directors, detail.directors),
    ] {
        if !added.is_empty() {
            *names = added;
        }
    }
    let shelves = async {
        let pool = state.pool.current();
        if pool.titles.is_empty() || !viewer.browses() {
            return Vec::new();
        }
        let (signals, others) = signals(&state, viewer.id(), &pool).await;
        let user = viewer.id().to_owned();
        tokio::task::spawn_blocking(move || {
            Shelves::new(&pool, &signals, &others, &user, Utc::now()).related(&title)
        })
        .await
        .unwrap_or_default()
    };
    let (shelves, owned) = tokio::join!(shelves, neighbours(&state, &viewer, &files));
    let mut rows: Vec<_> = shelves.into_iter().map(HomeRow::shelf).collect();
    if !owned.is_empty() {
        let row = HomeRow::posters("library", "More from the library", owned);
        // Own videos lead to other own videos, films to similar films.
        let place = if is_local(&id) { 0 } else { rows.len() };
        rows.insert(place, row);
    }
    Ok(Json(Related { rows }))
}

/// Other titles of the library, those of the same folder first, then the newest.
async fn neighbours(state: &AppState, viewer: &Viewer, own: &[LibraryFile]) -> Vec<TitleSummary> {
    if own.is_empty() || !viewer.reads_library() {
        return Vec::new();
    }
    let files = or_empty(viewer.library(state).await, "library");
    let mut titles = library::neighbours(&files, own);
    titles.truncate(LIBRARY_ROW);
    Extras::new(or_empty(state.store.title_extras().await, "library")).apply(&mut titles);
    titles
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
        if is_local(&id) || !viewer.browses() {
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
