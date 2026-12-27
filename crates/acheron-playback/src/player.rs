//! [`FfmpegPlayer`]: opens, finds and ends sessions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use acheron_core::config::PlaybackConfig;
use acheron_core::playback::{
    Canvas, Frame, FrameShape, Look, MediaFacts, PlaybackInput, PlaybackMode, PlaybackRequest,
    SessionInfo, Shot, SubtitleTrack,
};
use acheron_core::ports::{MediaBody, Player};
use acheron_core::stream::ExternalSubtitle;
use acheron_core::{CoreError, CoreResult};
use async_trait::async_trait;
use chrono::Utc;
use futures_util::StreamExt;
use tokio::sync::{OnceCell, OwnedSemaphorePermit, Semaphore, watch};
use tokio::time::Instant;
use uuid::Uuid;

use crate::args::SubtitleOutput;
use crate::decision::{self, Plan, VideoAction};
use crate::hls::{self, Hls};
use crate::look::Eye;
use crate::probe::{self, Media};
use crate::session::{self, External, Resources, Session, Source};
use crate::{args, direct, frame, process, subtitles};
use acheron_core::language;

/// Opening ends before the default request timeout of the server (30 s), so that the user gets a
/// reason instead of a timeout.
const OPEN_TIMEOUT: Duration = Duration::from_secs(27);
const PROBE_TIMEOUT: Duration = Duration::from_secs(20);
/// Probes of the library scanner at the same time.
const MAX_PROBES: usize = 3;
/// A subtitle request waits this long for a running extraction before it answers with a part.
const EXTRACTION_WAIT: Duration = Duration::from_secs(3);

/// Notice videos ("download failed", "wrong password") are small. An episode out of a pack is also
/// much smaller than announced, but never this small.
const NOTICE_MAX_BYTES: u64 = 25 * 1024 * 1024;

fn is_notice(announced: Option<u64>, actual: Option<u64>) -> bool {
    matches!((announced, actual), (Some(announced), Some(actual))
        if actual < NOTICE_MAX_BYTES && actual < announced / 10)
}

/// [`Player`] on top of the `ffmpeg` and `ffprobe` programs.
pub struct FfmpegPlayer {
    config: PlaybackConfig,
    client: reqwest::Client,
    sessions: Arc<Sessions>,
    slots: Arc<Semaphore>,
    transcodes: Arc<Semaphore>,
    probes: Semaphore,
    can_tonemap: OnceCell<bool>,
}

#[derive(Default)]
struct Sessions {
    map: Mutex<Registry>,
}

#[derive(Default)]
struct Registry {
    by_id: HashMap<Uuid, Arc<Session>>,
    is_shut_down: bool,
}

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, Registry> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn insert(&self, id: Uuid, session: Arc<Session>) -> CoreResult<()> {
        let mut registry = self.lock();
        if registry.is_shut_down {
            return Err(CoreError::Unavailable("Acheron is shutting down.".into()));
        }
        registry.by_id.insert(id, session);
        report_active(&registry);
        Ok(())
    }

    /// Sessions of others look like missing ones.
    fn get(&self, owner: &str, id: Uuid) -> CoreResult<Arc<Session>> {
        let session = self
            .lock()
            .by_id
            .get(&id)
            .filter(|s| s.owner == owner)
            .cloned()
            .ok_or_else(|| CoreError::NotFound("session".into()))?;
        session.touch();
        Ok(session)
    }

    fn take(&self, matches: impl Fn(&Session) -> bool) -> Vec<Arc<Session>> {
        let mut registry = self.lock();
        let taken = registry
            .by_id
            .extract_if(|_, session| matches(session))
            .map(|(_, session)| session)
            .collect();
        report_active(&registry);
        taken
    }

    async fn end(&self, matches: impl Fn(&Session) -> bool) {
        let sessions = self.take(matches);
        futures_util::future::join_all(sessions.iter().map(|s| s.end())).await;
    }
}

fn report_active(registry: &Registry) {
    metrics::gauge!("acheron_playback_sessions").set(registry.by_id.len() as f64);
}

/// Ends idle sessions, and all of them when `shutdown` completes or the player is dropped.
async fn supervise(
    sessions: Weak<Sessions>,
    idle_timeout: Duration,
    shutdown: impl Future<Output = ()> + Send,
) {
    let mut shutdown = std::pin::pin!(shutdown);
    let period = (idle_timeout / 4).clamp(Duration::from_millis(100), Duration::from_secs(5));
    loop {
        let is_shutdown = tokio::select! {
            () = &mut shutdown => true,
            () = tokio::time::sleep(period) => false,
        };
        let Some(sessions) = sessions.upgrade() else {
            return;
        };
        if is_shutdown {
            sessions.lock().is_shut_down = true;
            sessions.end(|_| true).await;
            return;
        }
        sessions.end(|s| s.idle() > idle_timeout).await;
    }
}

impl FfmpegPlayer {
    /// Prepares the cache directory and removes sessions of an earlier run. All sessions end when
    /// `shutdown` completes, e.g. `token.cancelled_owned()`. Must be called inside a Tokio runtime.
    pub fn new(
        config: PlaybackConfig,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&config.cache_dir)
            .and_then(|()| session::clean(&config.cache_dir))
            .map_err(|e| anyhow::anyhow!("playback.cache_dir cannot be used: {e}"))?;
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .no_gzip()
            .build()?;
        let sessions = Arc::new(Sessions::default());
        tokio::spawn(supervise(
            Arc::downgrade(&sessions),
            Duration::from_secs(config.idle_timeout_secs),
            shutdown,
        ));
        Ok(Self {
            client,
            sessions,
            slots: Arc::new(Semaphore::new(config.max_sessions)),
            transcodes: Arc::new(Semaphore::new(config.max_transcodes)),
            probes: Semaphore::new(MAX_PROBES),
            can_tonemap: OnceCell::new(),
            config,
        })
    }

    async fn open_session(&self, request: PlaybackRequest) -> CoreResult<SessionInfo> {
        let slot = reserve(
            &self.slots,
            "Too many playback sessions are running. Please try again later.",
        )?;
        let media = probe::probe(&self.config.ffprobe, &request.input, PROBE_TIMEOUT).await?;
        if is_notice(request.announced_bytes, media.size_bytes) {
            tracing::info!(announced = ?request.announced_bytes, actual = ?media.size_bytes, "notice video instead of the source");
            return Err(CoreError::Upstream(
                "This source is not available. Please choose another one.".into(),
            ));
        }
        if let Some(code) = &request.required_language
            && !decision::may_speak(&media, code)
        {
            return Err(CoreError::NotFound("audio in the wanted language".into()));
        }
        let plan = decision::decide(&media, &request, self.config.transcode_max_height)?;
        let mut permits = vec![slot];
        if plan.mode == PlaybackMode::Transcode {
            permits.push(reserve(
                &self.transcodes,
                "Too many videos are being converted. Please choose another source or try again later.",
            )?);
        }

        let id = Uuid::new_v4();
        let resources = Resources::create(&self.config.cache_dir, id, permits)
            .map_err(|e| anyhow::anyhow!("cannot create the session directory: {e}"))?;
        let embedded: Vec<SubtitleOutput> = media
            .subtitles
            .iter()
            .map(|s| {
                let path = resources.dir().join(format!("sub-{}.vtt", s.index));
                (s.index, path)
            })
            .collect();
        let (source, origin) = if plan.mode == PlaybackMode::Direct {
            let source = Source::Direct {
                input: request.input.clone(),
                content_type: media.container.content_type(),
                extraction: OnceCell::new(),
            };
            (source, 0.0)
        } else {
            let hls = self
                .start_hls(&request, &media, &plan, &embedded, &resources)
                .await?;
            let origin = hls.origin().await?;
            (Source::Hls(hls), origin)
        };

        let info = describe(id, &request, media, &plan, origin.max(0.0));
        let external = request
            .external_subtitles
            .into_iter()
            .map(|subtitle| External {
                subtitle,
                text: OnceCell::new(),
            })
            .collect();
        let session = Arc::new(Session {
            owner: request.owner,
            info: info.clone(),
            origin,
            source,
            embedded,
            external,
            resources,
            last_seen: Mutex::new(Instant::now()),
        });
        self.sessions.insert(id, session)?;
        metrics::counter!("acheron_playback_sessions_total", "mode" => mode_name(plan.mode))
            .increment(1);
        tracing::info!(session = %id, mode = mode_name(plan.mode), "playback session opened");
        Ok(info)
    }

    async fn start_hls(
        &self,
        request: &PlaybackRequest,
        media: &Media,
        plan: &Plan,
        embedded: &[SubtitleOutput],
        resources: &Resources,
    ) -> CoreResult<Arc<Hls>> {
        let start_secs = clamp_start(request.start_secs, media.duration_secs);
        let needs_tonemap = matches!(plan.video, VideoAction::H264 { hdr: Some(_), .. });
        let arguments = args::hls(&args::HlsJob {
            input: &request.input,
            plan,
            start_secs,
            preset: &self.config.transcode_preset,
            can_tonemap: needs_tonemap && self.can_tonemap().await,
            subtitles: embedded,
        })?;
        let child = process::command(&self.config.ffmpeg, &arguments)
            .spawn()
            .map_err(|e| anyhow::anyhow!("cannot start ffmpeg: {e}"))?;
        let hls = Arc::new(Hls::new(
            resources.dir().to_owned(),
            start_secs,
            hls::session_budget(self.config.max_sessions),
        ));
        let duration = media.duration_secs;
        resources.spawn({
            let hls = hls.clone();
            async move { hls.run(child, duration).await }
        });
        Ok(hls)
    }

    /// For the library, a few at a time.
    async fn media(&self, input: &PlaybackInput) -> CoreResult<Media> {
        let _permit = self.probes.acquire().await.map_err(anyhow::Error::from)?;
        probe::probe(&self.config.ffprobe, input, PROBE_TIMEOUT)
            .await
            .inspect_err(|_| {
                metrics::counter!("acheron_playback_errors_total", "stage" => "probe").increment(1);
            })
    }

    fn eye(&self) -> Eye<'_> {
        Eye {
            ffmpeg: &self.config.ffmpeg,
            permits: &self.probes,
        }
    }

    /// Whether this ffmpeg can convert HDR colours properly.
    async fn can_tonemap(&self) -> bool {
        *self
            .can_tonemap
            .get_or_init(|| async {
                let list = process::command(
                    &self.config.ffmpeg,
                    &["-hide_banner", "-filters"].map(Into::into),
                )
                .output()
                .await;
                let found = list.is_ok_and(|out| {
                    let text = String::from_utf8_lossy(&out.stdout).into_owned();
                    let has = |name| text.lines().any(|l| l.split(' ').any(|w| w == name));
                    has("zscale") && has("tonemap")
                });
                if !found {
                    tracing::warn!("ffmpeg lacks zscale or tonemap, HDR will look pale");
                }
                found
            })
            .await
    }

    /// Runs one ffmpeg for all embedded subtitles of a `direct` session, so the source is read
    /// only once.
    fn extract(
        &self,
        input: &PlaybackInput,
        session: &Session,
    ) -> CoreResult<watch::Receiver<bool>> {
        let mut child = process::command(
            &self.config.ffmpeg,
            &args::extract_subtitles(input, &session.embedded)?,
        )
        .stdout(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("cannot start ffmpeg: {e}"))?;
        let (done, receiver) = watch::channel(false);
        session.resources.spawn(async move {
            let errors = match child.stderr.take() {
                Some(stderr) => process::tail(stderr).await,
                None => String::new(),
            };
            let status = child.wait().await;
            if !status.is_ok_and(|s| s.success()) {
                tracing::warn!(errors, "subtitle extraction failed");
            }
            done.send_replace(true);
        });
        Ok(receiver)
    }

    async fn embedded_subtitle(
        &self,
        session: &Session,
        path: &std::path::Path,
    ) -> CoreResult<String> {
        let is_complete = match &session.source {
            // Asked before reading, so a complete text is never cut off.
            Source::Hls(hls) => hls.has_ended(),
            Source::Direct {
                input, extraction, ..
            } => {
                let mut done = extraction
                    .get_or_try_init(|| async { self.extract(input, session) })
                    .await?
                    .clone();
                tokio::time::timeout(EXTRACTION_WAIT, done.wait_for(|done| *done))
                    .await
                    .is_ok()
            }
        };
        let raw = match tokio::fs::read(path).await {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(anyhow::Error::from(e).into()),
        };
        Ok(subtitles::shift(
            &String::from_utf8_lossy(&raw),
            session.origin,
            is_complete,
        ))
    }
}

fn reserve(limit: &Arc<Semaphore>, message: &str) -> CoreResult<OwnedSemaphorePermit> {
    limit
        .clone()
        .try_acquire_owned()
        .map_err(|_| CoreError::Unavailable(message.into()))
}

fn mode_name(mode: PlaybackMode) -> &'static str {
    match mode {
        PlaybackMode::Direct => "direct",
        PlaybackMode::Remux => "remux",
        PlaybackMode::Transcode => "transcode",
    }
}

fn clamp_start(start: f64, duration: Option<f64>) -> f64 {
    let start = if start.is_finite() {
        start.max(0.0)
    } else {
        0.0
    };
    duration.map_or(start, |d| start.min((d - 1.0).max(0.0)))
}

fn describe(
    id: Uuid,
    request: &PlaybackRequest,
    media: Media,
    plan: &Plan,
    offset_secs: f64,
) -> SessionInfo {
    let embedded = media
        .subtitles
        .iter()
        .map(|s| (s.language.clone(), s.label.clone(), s.forced));
    let labels = probe::unique(
        &request
            .external_subtitles
            .iter()
            .map(|s| (external_label(s), s.label.clone()))
            .collect::<Vec<_>>(),
    );
    let external = request
        .external_subtitles
        .iter()
        .zip(labels)
        .map(|(s, label)| (language::normalize(&s.language), label, false));
    let subtitles = (0..)
        .zip(embedded.chain(external))
        .map(|(id, (language, label, forced))| SubtitleTrack {
            id,
            language,
            label,
            forced,
        })
        .collect();
    let video = media.video;
    SessionInfo {
        id,
        mode: plan.mode,
        duration_secs: media.duration_secs,
        offset_secs,
        hdr: video.as_ref().is_some_and(|v| v.hdr.is_some())
            && plan.mode != PlaybackMode::Transcode,
        width: video.as_ref().map(|v| v.width),
        height: video.as_ref().map(|v| v.height),
        video_codec: video.map(|v| v.codec),
        audio_index: plan.audio.map(|(index, _)| index),
        audio_tracks: media.audio.into_iter().map(|a| a.track).collect(),
        subtitles,
        chapters: media.chapters,
        created_at: Utc::now(),
    }
}

fn external_label(subtitle: &ExternalSubtitle) -> String {
    let language = language::normalize(&subtitle.language);
    language.map_or_else(
        || subtitle.label.clone().unwrap_or_else(|| "Unknown".into()),
        |code| format!("{}, external", language::name(&code)),
    )
}

/// Reading a file counts as a sign of life, and the end of the session ends the body.
fn follow(body: MediaBody, session: &Arc<Session>) -> MediaBody {
    let session = Arc::downgrade(session);
    MediaBody {
        body: body
            .body
            .map(move |chunk| {
                session
                    .upgrade()
                    .ok_or_else(|| std::io::Error::other("session closed"))?
                    .touch();
                chunk
            })
            .boxed(),
        ..body
    }
}

#[async_trait]
impl Player for FfmpegPlayer {
    async fn open(&self, request: PlaybackRequest) -> CoreResult<SessionInfo> {
        let result = tokio::time::timeout(OPEN_TIMEOUT, self.open_session(request))
            .await
            .unwrap_or_else(|_| {
                Err(CoreError::Upstream(
                    "The source did not answer in time.".into(),
                ))
            });
        if result.is_err() {
            metrics::counter!("acheron_playback_errors_total", "stage" => "open").increment(1);
        }
        result
    }

    async fn info(&self, owner: &str, id: Uuid) -> CoreResult<SessionInfo> {
        Ok(self.sessions.get(owner, id)?.info.clone())
    }

    async fn touch(&self, owner: &str, id: Uuid) -> CoreResult<()> {
        self.sessions.get(owner, id).map(drop)
    }

    async fn close(&self, owner: &str, id: Uuid) -> CoreResult<()> {
        self.sessions.get(owner, id)?;
        self.sessions.end(|s| s.info.id == id).await;
        Ok(())
    }

    async fn file(&self, owner: &str, id: Uuid, range: Option<&str>) -> CoreResult<MediaBody> {
        let session = self.sessions.get(owner, id)?;
        let Source::Direct {
            input,
            content_type,
            ..
        } = &session.source
        else {
            return Err(CoreError::NotFound("file".into()));
        };
        let body = match input {
            PlaybackInput::File(path) => direct::local(path, content_type, range).await?,
            PlaybackInput::Remote { url, headers } => {
                direct::remote(&self.client, url, headers, content_type, range).await?
            }
        };
        Ok(follow(body, &session))
    }

    async fn hls(&self, owner: &str, id: Uuid, name: &str) -> CoreResult<MediaBody> {
        let session = self.sessions.get(owner, id)?;
        match &session.source {
            Source::Hls(hls) => hls.serve(name).await,
            Source::Direct { .. } => Err(CoreError::NotFound("segment".into())),
        }
    }

    async fn canvas(&self, input: &PlaybackInput) -> CoreResult<Canvas> {
        let media = self.media(input).await?;
        Ok(self.eye().canvas(input, &media).await)
    }

    async fn look(&self, input: &PlaybackInput) -> CoreResult<Look> {
        let media = self.media(input).await?;
        self.eye().look(input, &media).await
    }

    async fn frame(
        &self,
        input: &PlaybackInput,
        canvas: &Canvas,
        shot: Shot,
        shape: FrameShape,
    ) -> CoreResult<Frame> {
        let can_tonemap = canvas.hdr.is_some() && self.can_tonemap().await;
        // The very end has no picture any more.
        let at_secs = canvas
            .duration_secs
            .map_or(shot.at_secs, |end| shot.at_secs.min((end - 0.5).max(0.0)));
        let shot = Shot { at_secs, ..shot };
        let _permit = self.probes.acquire().await.map_err(anyhow::Error::from)?;
        frame::frame(&self.config.ffmpeg, input, canvas, shot, shape, can_tonemap).await
    }

    async fn subtitle(&self, owner: &str, id: Uuid, track: u32) -> CoreResult<String> {
        let session = self.sessions.get(owner, id)?;
        let track = track as usize;
        if let Some((_, path)) = session.embedded.get(track) {
            return self.embedded_subtitle(&session, path).await;
        }
        let external = track
            .checked_sub(session.embedded.len())
            .and_then(|n| session.external.get(n))
            .ok_or_else(|| CoreError::NotFound("subtitle".into()))?;
        let text = external
            .text
            .get_or_try_init(|| {
                subtitles::load_external(&self.client, &self.config.ffmpeg, &external.subtitle)
            })
            .await?;
        Ok(subtitles::shift(text, session.origin, true))
    }

    async fn probe(&self, input: &PlaybackInput) -> CoreResult<MediaFacts> {
        Ok(self.media(input).await?.facts())
    }

    fn active_sessions(&self) -> usize {
        self.sessions.lock().by_id.len()
    }
}

#[cfg(test)]
mod tests {
    use super::is_notice;

    #[test]
    fn notice_videos_are_recognised_by_their_size() {
        const MIB: u64 = 1024 * 1024;
        assert!(is_notice(Some(400 * MIB), Some(3 * MIB)));
        assert!(!is_notice(Some(400 * MIB), Some(390 * MIB)));
        assert!(
            !is_notice(Some(40_000 * MIB), Some(300 * MIB)),
            "episode of a pack"
        );
        assert!(!is_notice(Some(20 * MIB), Some(18 * MIB)), "short film");
        assert!(!is_notice(None, Some(3 * MIB)));
        assert!(!is_notice(Some(400 * MIB), None));
    }
}
