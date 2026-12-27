use std::sync::Arc;

use acheron_core::CoreError;
use acheron_core::media::Episode;
use acheron_core::playback::{PlaybackMode, SessionInfo};
use acheron_core::stream::StreamInfo;
use acheron_core::user::Progress;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, LOCATION, RANGE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{SubsecRound as _, Utc};
use kronos_http::{ApiError, ApiResult, Json, Path};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::opening::{self, OpenPlayback};
use crate::access::Viewer;
use crate::domain::progress::is_started;
use crate::error::AppResult;
use crate::media;
use crate::sessions::{Playing, PlayingTitle};
use crate::state::AppState;
use crate::titles::check_id;

/// Longer than any film; keeps nonsense out of the database.
const MAX_SECS: f64 = 1_000_000.0;
const MAX_CODECS: usize = 32;
const MAX_HEIGHT: std::ops::RangeInclusive<u32> = 144..=4320;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSession {
    #[serde(flatten)]
    session: SessionInfo,
    start_secs: f64,
    url: String,
    stream: StreamInfo,
    title: PlayingTitle,
    next_episode: Option<Episode>,
}

impl PlaybackSession {
    fn new(session: SessionInfo, playing: &Playing) -> Self {
        let path = match session.mode {
            PlaybackMode::Direct => "file",
            PlaybackMode::Remux | PlaybackMode::Transcode => "hls/index.m3u8",
        };
        Self {
            url: format!("/api/v1/playback/{}/{path}", session.id),
            session,
            start_secs: playing.start_secs,
            stream: playing.stream.clone(),
            title: playing.title.clone(),
            next_episode: playing.next_episode.clone(),
        }
    }
}

pub(super) fn check_secs(field: &str, secs: f64) -> ApiResult<()> {
    if secs.is_finite() && (0.0..=MAX_SECS).contains(&secs) {
        return Ok(());
    }
    Err(ApiError::validation("the time is not valid")
        .field(field, format!("must be between 0 and {MAX_SECS}")))
}

fn check_open(body: &OpenPlayback) -> ApiResult<()> {
    check_id("titleId", &body.title_id)?;
    check_id("videoId", &body.video_id)?;
    if let Some(secs) = body.start_secs {
        check_secs("startSecs", secs)?;
    }
    if body.max_height.is_some_and(|h| !MAX_HEIGHT.contains(&h)) {
        return Err(ApiError::validation("the height is not valid")
            .field("maxHeight", "must be between 144 and 4320"));
    }
    let caps = &body.capabilities;
    if caps.video_codecs.len() > MAX_CODECS || caps.audio_codecs.len() > MAX_CODECS {
        return Err(ApiError::validation("too many codecs")
            .field("capabilities", format!("at most {MAX_CODECS} codecs")));
    }
    Ok(())
}

pub async fn open(
    viewer: Viewer,
    State(state): State<AppState>,
    Json(body): Json<OpenPlayback>,
) -> AppResult<Response> {
    check_open(&body)?;
    forget_ended(&state).await;
    let (session, playing) = opening::open(&state, &viewer, &body).await?;
    state.sessions.insert(session.id, Arc::clone(&playing));
    let location = format!("/api/v1/playback/{}", session.id);
    Ok((
        StatusCode::CREATED,
        [(LOCATION, location)],
        Json(PlaybackSession::new(session, &playing)),
    )
        .into_response())
}

/// The player ends idle sessions on its own; what the server knows about them goes here.
async fn forget_ended(state: &AppState) {
    for (id, playing) in state.sessions.all() {
        if let Err(CoreError::NotFound(_)) = state.player.info(&playing.owner, id).await {
            state.sessions.remove(&playing.owner, id);
        }
    }
}

fn unknown_session() -> CoreError {
    CoreError::NotFound("Playback session".to_owned())
}

pub async fn session(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<PlaybackSession>> {
    let session = state.player.info(viewer.account(), id).await?;
    let playing = state
        .sessions
        .get(viewer.account(), id)
        .ok_or_else(unknown_session)?;
    Ok(Json(PlaybackSession::new(session, &playing)))
}

pub async fn close(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    // What is played stays known until the next session opens: a browser that leaves sends its
    // last position and this request side by side, in any order.
    state.player.close(viewer.account(), id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `paused` is part of the contract, but nothing depends on it: a paused player stays open too.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressReport {
    position_secs: f64,
    duration_secs: f64,
}

pub async fn progress(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<ProgressReport>,
) -> AppResult<StatusCode> {
    check_secs("positionSecs", body.position_secs)?;
    check_secs("durationSecs", body.duration_secs)?;
    let playing = state
        .sessions
        .get(viewer.account(), id)
        .ok_or_else(unknown_session)?;
    // Saved first: the last report of a player may arrive after its session has ended.
    save(&state, &playing.person, &playing, &body).await?;
    state.player.touch(viewer.account(), id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn save(
    state: &AppState,
    user: &str,
    playing: &Playing,
    report: &ProgressReport,
) -> AppResult<()> {
    let title = &playing.title;
    let duration_secs = playing
        .duration_secs
        .filter(|d| *d > 0.0)
        .unwrap_or(report.duration_secs);
    let position_secs = if duration_secs > 0.0 {
        report.position_secs.min(duration_secs)
    } else {
        report.position_secs
    };
    if !is_started(position_secs, duration_secs) {
        // A look into a watched video does not make it unwatched.
        let earlier = state.store.title_progress(user, &title.id).await?;
        if earlier
            .iter()
            .any(|p| p.video_id == title.video_id && p.watched)
        {
            return Ok(());
        }
    }
    let entry = Progress {
        title_id: title.id.clone(),
        kind: title.kind,
        video_id: title.video_id.clone(),
        season: title.season,
        episode: title.episode,
        name: title.name.clone(),
        episode_name: title.episode_name.clone(),
        poster: title.poster.clone(),
        background: title.background.clone(),
        position_secs,
        duration_secs,
        watched: Progress::is_finished(position_secs, duration_secs),
        binge_group: playing.stream.binge_group.clone(),
        updated_at: Utc::now().trunc_subsecs(6),
    };
    Ok(state.store.save_progress(user, &entry).await?)
}

pub async fn file(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let range = headers.get(RANGE).and_then(|v| v.to_str().ok());
    let body = state.player.file(viewer.account(), id, range).await?;
    media::respond(body, media::NEVER)
}

pub async fn hls(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((id, name)): Path<(Uuid, String)>,
) -> AppResult<Response> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    if name.starts_with('.') || name.len() > 64 || !name.chars().all(plain) {
        return Err(ApiError::not_found("Segment not found").into());
    }
    let cache = if name.rsplit('.').next() == Some("m3u8") {
        media::NEVER
    } else {
        media::SHORT
    };
    let body = state.player.hls(viewer.account(), id, &name).await?;
    media::respond(body, cache)
}

pub async fn subtitle(
    viewer: Viewer,
    State(state): State<AppState>,
    Path((id, track)): Path<(Uuid, u32)>,
) -> AppResult<Response> {
    let text = state.player.subtitle(viewer.account(), id, track).await?;
    Ok((
        [
            (CONTENT_TYPE, "text/vtt; charset=utf-8"),
            (CACHE_CONTROL, media::SHORT),
        ],
        text,
    )
        .into_response())
}
