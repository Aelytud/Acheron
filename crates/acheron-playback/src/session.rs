//! One playback session and everything it owns.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use acheron_core::playback::{PlaybackInput, SessionInfo};
use acheron_core::stream::ExternalSubtitle;
use tokio::runtime::Handle;
use tokio::sync::{OnceCell, OwnedSemaphorePermit, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::args::SubtitleOutput;
use crate::hls::Hls;

const DIR_PREFIX: &str = "session-";

/// Processes, files and limits of a session. They end together: first ffmpeg, then the directory,
/// then the place in the limits is free again.
pub struct Resources {
    dir: PathBuf,
    inner: Mutex<Option<Inner>>,
}

struct Inner {
    tasks: Vec<JoinHandle<()>>,
    dir: PathBuf,
    permits: Vec<OwnedSemaphorePermit>,
}

impl Inner {
    async fn release(self) {
        for task in &self.tasks {
            task.abort();
        }
        for task in self.tasks {
            // Dropping the task kills its ffmpeg.
            let _ = task.await;
        }
        if let Err(error) = tokio::fs::remove_dir_all(&self.dir).await {
            tracing::warn!(%error, "session directory cannot be removed");
        }
        drop(self.permits);
    }
}

impl Resources {
    pub fn create(
        cache_dir: &Path,
        id: uuid::Uuid,
        permits: Vec<OwnedSemaphorePermit>,
    ) -> std::io::Result<Self> {
        let dir = cache_dir.join(format!("{DIR_PREFIX}{id}"));
        std::fs::create_dir(&dir)?;
        Ok(Self {
            dir: dir.clone(),
            inner: Mutex::new(Some(Inner {
                tasks: Vec::new(),
                dir,
                permits,
            })),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn take(&self) -> Option<Inner> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Runs `work` until the session ends. Does nothing if it has ended already.
    pub fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(inner) = inner.as_mut() {
            inner.tasks.push(tokio::spawn(work));
        }
    }

    pub async fn release(&self) {
        let inner = self.take();
        if let Some(inner) = inner {
            inner.release().await;
        }
    }
}

/// Covers requests that are cancelled while a session is being opened.
impl Drop for Resources {
    fn drop(&mut self) {
        if let Some(inner) = self.take()
            && let Ok(runtime) = Handle::try_current()
        {
            runtime.spawn(inner.release());
        }
    }
}

/// Removes what an earlier run left behind: directories named like those of [`Resources`].
pub fn clean(cache_dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(cache_dir)? {
        let entry = entry?;
        let is_session = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix(DIR_PREFIX))
            .is_some_and(|id| uuid::Uuid::try_parse(id).is_ok());
        // The type of a symlink is not followed.
        if is_session && entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

pub enum Source {
    Direct {
        input: PlaybackInput,
        content_type: &'static str,
        /// Extraction of the embedded subtitles, started by the first request for one. The value
        /// turns true at its end.
        extraction: OnceCell<watch::Receiver<bool>>,
    },
    Hls(Arc<Hls>),
}

pub struct External {
    pub subtitle: ExternalSubtitle,
    /// WebVTT with the times of the title.
    pub text: OnceCell<String>,
}

pub struct Session {
    pub owner: String,
    pub info: SessionInfo,
    /// Title second of media time 0. `info.offset_secs` is the same without the few milliseconds
    /// of encoder delay before second 0.
    pub origin: f64,
    pub source: Source,
    /// The ids of the subtitles count through both lists.
    pub embedded: Vec<SubtitleOutput>,
    pub external: Vec<External>,
    pub resources: Resources,
    pub last_seen: Mutex<Instant>,
}

impl Session {
    pub fn touch(&self) {
        *self
            .last_seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    pub fn idle(&self) -> Duration {
        self.last_seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed()
    }

    pub async fn end(&self) {
        if let Source::Hls(hls) = &self.source {
            hls.close();
        }
        self.resources.release().await;
    }
}
