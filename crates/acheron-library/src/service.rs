use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use acheron_core::config::{LibraryConfig, LibraryFolder};
use acheron_core::media::{
    FileMatch, LOCAL_PREFIX, LibraryFile, MediaKind, ScanStatus, TitleDetail,
};
use acheron_core::playback::PlaybackInput;
use acheron_core::ports::{Library, Metadata, Player, Store};
use acheron_core::{CoreError, CoreResult};
use async_trait::async_trait;
use chrono::{TimeDelta, Utc};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::matching::{find_matches, set_title};
use crate::pictures::take_pictures;
use crate::plan::planned;
use crate::scan::{describe, scan};
use crate::seafile::Seafile;
use crate::walk::FileSource;

/// Long enough for a file that was just copied to count as finished.
const FOLLOW_UP_DELAY: Duration = Duration::from_secs(90);
/// Longest pause between follow-ups when there are no regular scans.
const MAX_FOLLOW_UP_DELAY: Duration = Duration::from_secs(3600);

/// A disk that is away for repair or during a holiday should not cost the matches.
const GRACE_PERIOD: Duration = Duration::from_hours(14 * 24);

/// The library of the configured folders and of Seafile. Cheap to clone.
#[derive(Clone)]
pub struct LibraryService {
    inner: Arc<Inner>,
    timing: Timing,
}

#[derive(Debug, Clone, Copy)]
struct Timing {
    /// Until the scan that picks up files which were still being written.
    follow_up_delay: Duration,
    /// Until a missing file is deleted from the library.
    grace_period: Duration,
}

pub(crate) struct Inner {
    pub folders: Vec<LibraryFolder>,
    pub seafile: Option<Seafile>,
    interval: Duration,
    pub store: Arc<dyn Store>,
    pub metadata: Arc<dyn Metadata>,
    pub player: Arc<dyn Player>,
    pub cancelled: watch::Sender<bool>,
    status: Mutex<ScanStatus>,
    /// Number of scans started so far.
    started: AtomicU64,
    /// Held from reading to writing a file, so that a scan never undoes a match set meanwhile.
    writes: tokio::sync::Mutex<()>,
    pub pictures: Notify,
}

impl LibraryService {
    pub fn new(
        config: &LibraryConfig,
        seafile: Option<Seafile>,
        store: Arc<dyn Store>,
        metadata: Arc<dyn Metadata>,
        player: Arc<dyn Player>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                folders: config.folders.clone(),
                seafile,
                interval: Duration::from_secs(config.scan_interval_minutes.saturating_mul(60)),
                store,
                metadata,
                player,
                cancelled: watch::Sender::new(false),
                status: Mutex::default(),
                started: AtomicU64::new(0),
                writes: tokio::sync::Mutex::default(),
                pictures: Notify::new(),
            }),
            timing: Timing {
                follow_up_delay: FOLLOW_UP_DELAY,
                grace_period: GRACE_PERIOD,
            },
        }
    }

    /// Time until the scan that picks up files which were still being written.
    #[must_use]
    pub fn with_follow_up_delay(mut self, delay: Duration) -> Self {
        self.timing.follow_up_delay = delay;
        self
    }

    /// Time until a missing file is forgotten together with its match.
    #[must_use]
    pub fn with_grace_period(mut self, period: Duration) -> Self {
        self.timing.grace_period = period;
        self
    }

    /// Scans now and after every interval until `shutdown` resolves, which also stops a scan
    /// started by hand. With an interval of 0 there are only scans by hand.
    pub fn spawn(&self, shutdown: impl Future<Output = ()> + Send + 'static) -> JoinHandle<()> {
        let library = Arc::clone(&self.inner);
        let timing = self.timing;
        tokio::spawn(async move {
            tokio::select! {
                () = shutdown => {}
                () = library.scan_regularly(timing) => {}
                () = take_pictures(&library) => {}
            }
            library.cancelled.send_replace(true);
        })
    }
}

/// Marks the scan as finished however it ends.
struct RunningScan<'a>(&'a Inner);

impl Drop for RunningScan<'_> {
    fn drop(&mut self) {
        self.0.update_status(|s| {
            s.running = false;
            s.finished_at = Some(Utc::now());
        });
    }
}

impl Inner {
    fn is_configured(&self) -> bool {
        !self.folders.is_empty() || self.seafile.is_some()
    }

    pub async fn input(&self, source: &FileSource) -> CoreResult<PlaybackInput> {
        match (source, &self.seafile) {
            (FileSource::Local(path), _) => self.local_input(path).await,
            (FileSource::Seafile(path), Some(seafile)) => seafile.input(path).await,
            (FileSource::Seafile(path), None) => {
                Err(CoreError::NotFound(format!("File \"{path}\"")))
            }
        }
    }

    /// The file may have become a link since it was found.
    async fn local_input(&self, path: &Path) -> CoreResult<PlaybackInput> {
        let not_found = || CoreError::NotFound(format!("File \"{}\"", path.display()));
        let target = tokio::fs::canonicalize(path)
            .await
            .map_err(|_| not_found())?;
        let is_file = tokio::fs::metadata(&target)
            .await
            .is_ok_and(|m| m.is_file());
        for folder in &self.folders {
            if is_file
                && let Ok(root) = tokio::fs::canonicalize(&folder.path).await
                && target.starts_with(&root)
            {
                return Ok(PlaybackInput::File(target));
            }
        }
        Err(not_found())
    }

    fn status(&self) -> MutexGuard<'_, ScanStatus> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn update_status(&self, change: impl FnOnce(&mut ScanStatus)) {
        change(&mut self.status());
    }

    /// False if a scan is already running.
    fn begin(&self) -> bool {
        let mut status = self.status();
        if status.running {
            return false;
        }
        *status = ScanStatus {
            running: true,
            started_at: Some(Utc::now()),
            unmatched: status.unmatched,
            ..ScanStatus::default()
        };
        self.started.fetch_add(1, Ordering::SeqCst);
        true
    }

    async fn scan_regularly(&self, timing: Timing) {
        if !self.is_configured() || self.interval.is_zero() {
            return std::future::pending().await;
        }
        loop {
            if self.begin() {
                self.run_until_settled(timing).await;
            }
            tokio::time::sleep(self.interval).await;
        }
    }

    /// Scans again while files are still being written, with growing pauses. Call after
    /// [`Self::begin`].
    async fn run_until_settled(&self, timing: Timing) {
        let longest = if self.interval.is_zero() {
            MAX_FOLLOW_UP_DELAY
        } else {
            self.interval
        };
        let mut cancelled = self.cancelled.subscribe();
        let mut delay = timing.follow_up_delay.min(longest);
        while self.run(timing.grace_period).await {
            let started = self.started.load(Ordering::SeqCst);
            tokio::select! {
                () = tokio::time::sleep(delay) => {}
                _ = cancelled.wait_for(|c| *c) => return,
            }
            // A scan started meanwhile takes care of its own follow-ups.
            if self.started.load(Ordering::SeqCst) != started || !self.begin() {
                return;
            }
            delay = next_delay(delay, longest);
        }
    }

    /// Returns whether files were left out because they may still be written. Call after
    /// [`Self::begin`].
    async fn run(&self, grace_period: Duration) -> bool {
        let _running = RunningScan(self);
        let started = Instant::now();
        let mut cancelled = self.cancelled.subscribe();
        let result = tokio::select! {
            result = self.scan_and_count(grace_period) => result,
            _ = cancelled.wait_for(|c| *c) => {
                tracing::info!("library scan stopped");
                return false;
            }
        };
        let outcome = if result.is_ok() { "ok" } else { "error" };
        let has_unsettled = result.unwrap_or_else(|error| {
            let text = describe(&error);
            self.update_status(|s| s.errors.push(text));
            false
        });
        metrics::counter!("acheron_library_scans_total", "result" => outcome).increment(1);
        metrics::histogram!("acheron_library_scan_duration_seconds")
            .record(started.elapsed().as_secs_f64());
        let status = self.status().clone();
        tracing::info!(
            files = status.files_seen,
            added = status.added,
            removed = status.removed,
            unmatched = status.unmatched,
            problems = status.errors.len(),
            "library scanned"
        );
        has_unsettled
    }

    async fn scan_and_count(&self, grace_period: Duration) -> CoreResult<bool> {
        // After a long time switched off the server may start before its disks are mounted.
        let is_first = self.started.load(Ordering::SeqCst) <= 1;
        let expired_before = TimeDelta::from_std(grace_period)
            .ok()
            .and_then(|period| Utc::now().checked_sub_signed(period))
            .filter(|_| !is_first);
        let has_unsettled = scan(self, expired_before).await?;
        self.count_files().await?;
        self.pictures.notify_one();
        Ok(has_unsettled)
    }

    async fn count_files(&self) -> CoreResult<()> {
        let files = self.store.library_files().await?;
        let unmatched = files.iter().filter(|f| f.title_id.is_none()).count();
        metrics::gauge!("acheron_library_files").set(files.len() as f64);
        metrics::gauge!("acheron_library_files_unmatched").set(unmatched as f64);
        self.update_status(|s| s.unmatched = u64::try_from(unmatched).unwrap_or(u64::MAX));
        Ok(())
    }

    /// Stores what a scan found out, but keeps what a person decided about the match meanwhile.
    pub async fn save_scanned(&self, mut file: LibraryFile) -> CoreResult<()> {
        let _write = self.writes.lock().await;
        match self.store.library_file(file.id).await {
            Ok(current) if !(is_open(&current) && is_open(&file)) => {
                copy_match(&current, &mut file);
            }
            Ok(_) | Err(CoreError::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
        self.store.upsert_library_file(&file).await
    }

    /// Stores the match of a file unless it got one meanwhile.
    pub async fn save_match(&self, matched: &LibraryFile) -> CoreResult<()> {
        let _write = self.writes.lock().await;
        let mut file = self.store.library_file(matched.id).await?;
        if !is_open(&file) {
            return Ok(());
        }
        copy_match(matched, &mut file);
        self.store.upsert_library_file(&file).await
    }

    /// Forgets the match of a file and looks for one like a scan does.
    async fn match_again(&self, id: Uuid) -> CoreResult<LibraryFile> {
        let mut file = self.store.library_file(id).await?;
        file.match_locked = false;
        set_title(&mut file, None);
        let planned = planned(file, None, true);
        let found = find_matches(self.metadata.as_ref(), std::slice::from_ref(&planned)).await;
        let matched = match (found.files.into_iter().next(), found.problem) {
            (Some(matched), _) => matched,
            (None, Some(problem)) => return Err(CoreError::Upstream(problem)),
            (None, None) => planned.file,
        };

        let _write = self.writes.lock().await;
        let mut file = self.store.library_file(id).await?;
        copy_match(&matched, &mut file);
        self.store.upsert_library_file(&file).await?;
        Ok(file)
    }
}

fn next_delay(delay: Duration, longest: Duration) -> Duration {
    delay.saturating_mul(2).min(longest)
}

/// Waiting for a match.
fn is_open(file: &LibraryFile) -> bool {
    file.title_id.is_none() && !file.match_locked
}

fn copy_match(from: &LibraryFile, to: &mut LibraryFile) {
    to.kind = from.kind;
    to.season = from.season;
    to.episode = from.episode;
    to.title_id.clone_from(&from.title_id);
    to.title_name.clone_from(&from.title_name);
    to.title_poster.clone_from(&from.title_poster);
    to.match_locked = from.match_locked;
}

/// Listed, or newer than what the catalog knows.
fn is_plausible(title: &TitleDetail, season: u32, episode: u32) -> bool {
    const MAX_AHEAD: u32 = 50;
    let last = title.episodes.iter().map(|e| (e.season, e.episode)).max();
    let Some((last_season, _)) = last else {
        return true;
    };
    let last_episode = title
        .episodes
        .iter()
        .filter(|e| e.season == season)
        .map(|e| e.episode)
        .max();
    let is_listed = || {
        title
            .episodes
            .iter()
            .any(|e| (e.season, e.episode) == (season, episode))
    };
    let is_new = match last_episode {
        Some(last) => episode > last && episode - last <= MAX_AHEAD,
        // Specials are often missing altogether.
        None => season == last_season + 1 || season == 0,
    };
    is_listed() || (episode > 0 && is_new)
}

#[async_trait]
impl Library for LibraryService {
    fn is_configured(&self) -> bool {
        self.inner.is_configured()
    }

    async fn start_scan(&self) -> CoreResult<()> {
        if !self.is_configured() {
            return Err(CoreError::Unavailable("No library is configured".into()));
        }
        if !self.inner.begin() {
            return Err(CoreError::Conflict("A scan is already running".into()));
        }
        let library = Arc::clone(&self.inner);
        let timing = self.timing;
        tokio::spawn(async move { library.run_until_settled(timing).await });
        Ok(())
    }

    async fn status(&self) -> ScanStatus {
        self.inner.status().clone()
    }

    fn look_for_pictures(&self) {
        self.inner.pictures.notify_one();
    }

    async fn set_match(&self, file: Uuid, new: FileMatch) -> CoreResult<LibraryFile> {
        if new.automatic {
            return self.inner.match_again(file).await;
        }
        self.inner.store.library_file(file).await?;
        let (season, episode) = match new.kind {
            MediaKind::Movie => (None, None),
            MediaKind::Series => (new.season, new.episode),
        };
        let title = match &new.title_id {
            None => None,
            Some(id) if id.is_empty() || id.starts_with(LOCAL_PREFIX) => {
                return Err(CoreError::Invalid(
                    "A file can only be matched to a title of a catalog".into(),
                ));
            }
            Some(id) => {
                let title = self.inner.metadata.title(new.kind, id).await?;
                if new.kind == MediaKind::Series {
                    let (Some(season), Some(episode)) = (season, episode) else {
                        return Err(CoreError::Invalid(
                            "A series needs the season and the episode".into(),
                        ));
                    };
                    if !is_plausible(&title, season, episode) {
                        return Err(CoreError::Invalid(format!(
                            "\"{}\" has no episode {episode} in season {season}",
                            title.summary.name
                        )));
                    }
                }
                Some(title.summary)
            }
        };

        let _write = self.inner.writes.lock().await;
        let mut file = self.inner.store.library_file(file).await?;
        file.kind = new.kind;
        file.season = season;
        file.episode = episode;
        set_title(&mut file, title.as_ref());
        file.match_locked = true;
        self.inner.store.upsert_library_file(&file).await?;
        Ok(file)
    }

    async fn resolve(&self, file: &LibraryFile) -> CoreResult<PlaybackInput> {
        if let Some(seafile) = self
            .inner
            .seafile
            .as_ref()
            .filter(|s| s.name == file.folder)
        {
            return seafile.input(&file.path).await;
        }
        let folder = self
            .inner
            .folders
            .iter()
            .find(|f| f.name == file.folder)
            .ok_or_else(|| CoreError::NotFound(format!("Folder \"{}\"", file.folder)))?;
        let not_found = || CoreError::NotFound(format!("File \"{}\"", file.path));
        let relative = Path::new(&file.path);
        if !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(not_found());
        }
        let root = tokio::fs::canonicalize(&folder.path).await.map_err(|_| {
            CoreError::Unavailable(format!("Folder \"{}\" is not available", folder.name))
        })?;
        let path = tokio::fs::canonicalize(root.join(relative))
            .await
            .map_err(|_| not_found())?;
        let is_file = tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_file());
        if !path.starts_with(&root) || !is_file {
            return Err(not_found());
        }
        Ok(PlaybackInput::File(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_ups_back_off_to_the_interval() {
        let interval = Duration::from_secs(600);
        let delays: Vec<u64> =
            std::iter::successors(Some(FOLLOW_UP_DELAY), |d| Some(next_delay(*d, interval)))
                .take(5)
                .map(|d| d.as_secs())
                .collect();
        assert_eq!(delays, [90, 180, 360, 600, 600]);
    }
}
