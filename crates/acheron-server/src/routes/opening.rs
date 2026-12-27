//! Opens a playback session: which source, from which second, and what to try if it fails.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use acheron_core::access::WATCH;
use acheron_core::media::{LibraryFile, MediaKind};
use acheron_core::playback::{ClientCapabilities, PlaybackInput, PlaybackRequest, SessionInfo};
use acheron_core::stream::{
    ExternalSubtitle, ResolvedStream, StreamInfo, StreamLocation, StreamOrigin,
};
use acheron_core::user::{Preferences, Progress};
use acheron_core::{CoreError, CoreResult};
use chrono::Utc;
use serde::Deserialize;
use tokio::time::Instant;

use crate::access::Viewer;
use crate::domain::library;
use crate::domain::progress::{following_episode, resume_position};
use crate::domain::sources::{Before, Screen, claims, language_place, rank};
use crate::error::{AppResult, no_streams, open_failed, stream_expired};
use crate::sessions::{Playing, PlayingTitle};
use crate::state::AppState;
use crate::titles;

/// Remote sources tried when the server picks. Many of the older ones are incomplete by now, which
/// shows within a second or two.
const REMOTE_ATTEMPTS: usize = 6;
/// Those that claim the wanted language are tried in addition, before the others.
const CLAIMING_ATTEMPTS: usize = 10;
/// After so many false claims the title is hardly available in the wanted language.
const MAX_FALSE_CLAIMS: usize = 4;
/// Title data only decorates the player here, so it may not hold up the start for long.
const DETAIL_TIMEOUT: Duration = Duration::from_secs(5);
/// Time kept back to answer with a useful error before the server cuts the request off.
const RESERVE: Duration = Duration::from_secs(2);
/// A source gets at least this long, even if others are waiting for their turn.
const MIN_ATTEMPT: Duration = Duration::from_secs(8);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpenPlayback {
    pub kind: MediaKind,
    pub title_id: String,
    pub video_id: String,
    pub stream_id: Option<String>,
    pub binge_group: Option<String>,
    pub start_secs: Option<f64>,
    pub audio_index: Option<u32>,
    pub max_height: Option<u32>,
    #[serde(default)]
    pub capabilities: ClientCapabilities,
}

struct Source {
    info: StreamInfo,
    subtitles: Vec<ExternalSubtitle>,
    location: Location,
}

enum Location {
    File(Box<LibraryFile>),
    Input(PlaybackInput),
}

impl Source {
    fn file(file: LibraryFile) -> Self {
        Self {
            info: library::stream(&file),
            subtitles: Vec::new(),
            location: Location::File(Box::new(file)),
        }
    }

    async fn remote(state: &AppState, stream: ResolvedStream) -> CoreResult<Self> {
        let location = match stream.location {
            StreamLocation::Remote { url, headers } => Location::Input(PlaybackInput::Remote {
                url,
                headers: headers.into_iter().collect(),
            }),
            StreamLocation::Library { file_id } => {
                Location::File(Box::new(state.store.library_file(file_id).await?))
            }
        };
        Ok(Self {
            info: stream.info,
            subtitles: stream.subtitles,
            location,
        })
    }
}

/// Everything about the request that is the same for every source.
struct Opening<'a> {
    state: &'a AppState,
    viewer: &'a Viewer,
    body: &'a OpenPlayback,
    preferences: Preferences,
    languages: Vec<String>,
    start_secs: f64,
    deadline: Instant,
}

impl Opening<'_> {
    /// The wanted language that a source of the search claims to hold.
    fn claimed(&self, source: &Source) -> Option<String> {
        let is_remote = source.info.origin == StreamOrigin::Remote;
        (is_remote && claims(&source.info, &self.languages))
            .then(|| self.languages.first().cloned())
            .flatten()
    }

    async fn open(
        &self,
        source: &Source,
        required_language: Option<String>,
        until: Instant,
    ) -> CoreResult<SessionInfo> {
        let input = match &source.location {
            Location::Input(input) => input.clone(),
            Location::File(file) => self.state.library.resolve(file).await.map_err(|err| {
                tracing::warn!(file = %file.id, error = %err, "library file not available");
                CoreError::Upstream("The file is not available on the server".to_owned())
            })?,
        };
        let request = PlaybackRequest {
            owner: self.viewer.account().to_owned(),
            input,
            announced_bytes: source.info.size_bytes,
            external_subtitles: source.subtitles.clone(),
            capabilities: self.body.capabilities.clone(),
            start_secs: self.start_secs,
            audio_index: self.body.audio_index,
            preferred_languages: self.languages.clone(),
            required_language,
            max_height: self.body.max_height.or(self.preferences.max_height),
        };
        tokio::time::timeout_at(until, self.state.player.open(request))
            .await
            .unwrap_or_else(|_| {
                Err(CoreError::Upstream(
                    "The source did not answer in time".to_owned(),
                ))
            })
    }

    /// The first source that opens. The search also goes on if the server is at its limit for
    /// conversions, the next source may not need one; that problem is then the one reported,
    /// because it goes away by itself. Sources without the language they claim wait until no other
    /// one claims it.
    async fn first(
        &self,
        sources: Vec<Source>,
        failure: &mut Option<CoreError>,
    ) -> Option<(SessionInfo, Source)> {
        let mut sources = VecDeque::from(sources);
        let mut others = VecDeque::new();
        let mut false_claims = 0;
        loop {
            let required = sources
                .front()
                .filter(|_| false_claims < MAX_FALSE_CLAIMS)
                .and_then(|s| self.claimed(s));
            let next = if required.is_some() {
                sources.pop_front()
            } else {
                others.pop_front().or_else(|| sources.pop_front())
            };
            let source = next?;
            let now = Instant::now();
            let share = (self.deadline.saturating_duration_since(now) / 2).max(MIN_ATTEMPT);
            let until = if sources.is_empty() && others.is_empty() {
                self.deadline
            } else {
                self.deadline.min(now + share)
            };
            match self.open(&source, required, until).await {
                Ok(session) => return Some((session, source)),
                Err(CoreError::NotFound(_)) => {
                    tracing::info!(name = ?source.info.filename, "source lacks the language it claims");
                    false_claims += 1;
                    others.push_back(source);
                }
                Err(err) => {
                    tracing::info!(origin = ?source.info.origin, error = %err, "source did not open");
                    if !matches!(failure, Some(CoreError::Unavailable(_))) {
                        *failure = Some(err);
                    }
                }
            }
        }
    }

    async fn explicit(
        &self,
        id: &str,
        files: Vec<LibraryFile>,
    ) -> AppResult<(SessionInfo, Source)> {
        let source = if library::is_library_stream(id) {
            self.viewer.require_library()?;
            files
                .into_iter()
                .map(Source::file)
                .find(|s| s.info.id == id)
                .ok_or_else(stream_expired)?
        } else {
            self.viewer.require(WATCH)?;
            match self.state.sources.resolve(id).await {
                Ok(stream) => Source::remote(self.state, stream).await?,
                Err(CoreError::NotFound(_)) => return Err(stream_expired()),
                Err(err) => return Err(err.into()),
            }
        };
        let session = self
            .open(&source, None, self.deadline)
            .await
            .map_err(open_failed)?;
        Ok((session, source))
    }

    async fn automatic(
        &self,
        files: Vec<LibraryFile>,
        before: Before<'_>,
    ) -> AppResult<(SessionInfo, Source)> {
        let mut failure = None;
        let mut owned: Vec<_> = files.into_iter().map(Source::file).collect();
        owned.sort_by_cached_key(|s| language_place(&s.info.languages, &self.languages));
        if let Some(opened) = self.first(owned, &mut failure).await {
            return Ok(opened);
        }
        let may_search = self.viewer.browses() && !titles::is_local(&self.body.title_id);
        if may_search && self.state.sources.is_configured() {
            let search = self
                .state
                .sources
                .streams(self.body.kind, &self.body.video_id);
            let found = tokio::time::timeout_at(self.deadline, search)
                .await
                .unwrap_or_else(|_| {
                    Err(CoreError::Upstream(
                        "The search for sources took too long".to_owned(),
                    ))
                });
            let list = match (found, failure.take()) {
                (Ok(list), earlier) => {
                    failure = earlier;
                    list
                }
                // The file of the library was the better chance, its problem is worth more.
                (Err(_), Some(earlier)) => return Err(open_failed(earlier)),
                (Err(err), None) => return Err(err.into()),
            };
            let mut sources = Vec::new();
            let screen = Screen {
                capabilities: &self.body.capabilities,
                max_height: self.body.max_height.or(self.preferences.max_height),
            };
            let mut left = [REMOTE_ATTEMPTS, CLAIMING_ATTEMPTS];
            for stream in rank(list.streams, before, &self.languages, screen) {
                let left = &mut left[usize::from(claims(&stream.info, &self.languages))];
                if *left == 0 {
                    continue;
                }
                *left -= 1;
                sources.push(Source::remote(self.state, stream).await?);
            }
            if let Some(opened) = self.first(sources, &mut failure).await {
                return Ok(opened);
            }
        }
        Err(failure.map_or_else(no_streams, open_failed))
    }
}

pub async fn open(
    state: &AppState,
    viewer: &Viewer,
    body: &OpenPlayback,
) -> AppResult<(SessionInfo, Arc<Playing>)> {
    let limit = Duration::from_secs(state.config.server.request_timeout_secs);
    let deadline = Instant::now() + limit.saturating_sub(RESERVE);

    let files = titles::files(state, viewer, &body.title_id).await?;
    let (preferences, progress, detail) = tokio::join!(
        state.store.preferences(viewer.id()),
        state.store.title_progress(viewer.id(), &body.title_id),
        tokio::time::timeout(
            DETAIL_TIMEOUT,
            titles::detail(state, body.kind, &body.title_id, &files),
        ),
    );
    let progress = progress?;
    let detail = detail
        .ok()
        .and_then(Result::ok)
        .or_else(|| library::detail(&files));
    let episodes = detail.as_ref().map_or(&[][..], |d| &d.episodes);

    let earlier = progress.iter().find(|p| p.video_id == body.video_id);
    let preferences = preferences?;
    let opening = Opening {
        state,
        viewer,
        body,
        languages: preferences.audio_for(&viewer.language()),
        preferences,
        start_secs: body.start_secs.unwrap_or_else(|| resume_position(earlier)),
        deadline,
    };
    let (session, source) = if let Some(id) = &body.stream_id {
        opening.explicit(id, files).await?
    } else {
        let files = library::files_of_video(&files, &body.video_id, episodes);
        let before = body
            .binge_group
            .as_deref()
            .map_or_else(|| Before::Earlier(last_binge_group(&progress)), Before::Now);
        opening.automatic(files, before).await?
    };

    let playing = Arc::new(Playing {
        owner: viewer.account().to_owned(),
        person: viewer.id().to_owned(),
        title: PlayingTitle::new(
            body.kind,
            &body.title_id,
            &body.video_id,
            detail.as_ref(),
            &progress,
            &source.info,
        ),
        stream: source.info,
        next_episode: following_episode(episodes, &body.video_id, Utc::now()).cloned(),
        start_secs: actual_start(opening.start_secs, &session),
        duration_secs: session.duration_secs,
    });
    Ok((session, playing))
}

/// Where the title really begins to play: not after its end, and not before what the session holds.
fn actual_start(wanted: f64, session: &SessionInfo) -> f64 {
    let last = session
        .duration_secs
        .map_or(f64::INFINITY, |d| (d - 1.0).max(0.0));
    wanted.min(last).max(session.offset_secs)
}

fn last_binge_group(progress: &[Progress]) -> Option<&str> {
    progress
        .iter()
        .max_by_key(|p| p.updated_at)
        .and_then(|p| p.binge_group.as_deref())
}

#[cfg(test)]
mod tests {
    use acheron_core::playback::PlaybackMode;

    use super::*;

    #[test]
    fn playback_begins_inside_the_session() {
        let session = |duration_secs, offset_secs| SessionInfo {
            id: uuid::Uuid::nil(),
            mode: PlaybackMode::Remux,
            duration_secs,
            offset_secs,
            video_codec: None,
            width: None,
            height: None,
            hdr: false,
            audio_index: None,
            audio_tracks: Vec::new(),
            subtitles: Vec::new(),
            chapters: Vec::new(),
            created_at: Utc::now(),
        };
        let begins = |wanted: f64, expected: f64, session: &SessionInfo| {
            assert!((actual_start(wanted, session) - expected).abs() < f64::EPSILON);
        };
        begins(400.0, 400.0, &session(Some(1000.0), 396.0));
        begins(5000.0, 999.0, &session(Some(1000.0), 990.0));
        begins(400.0, 401.0, &session(None, 401.0));
    }
}
