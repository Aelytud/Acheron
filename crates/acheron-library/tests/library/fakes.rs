//! Metadata and player with fixed answers, and a library on temporary folders.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use acheron_core::config::{LibraryConfig, LibraryFolder};
use acheron_core::media::{
    CatalogInfo, CatalogPage, CatalogQuery, Episode, Focus, LibraryFile, MediaKind, ScanStatus,
    Scene, TitleDetail, TitleSummary,
};
use acheron_core::playback::{
    Canvas, Frame, FrameShape, Look, MediaFacts, PlaybackInput, PlaybackRequest, SessionInfo, Shot,
};
use acheron_core::ports::{Library as _, MediaBody, Metadata, Player, Store};
use acheron_core::{CoreError, CoreResult};
use acheron_db::MemoryStore;
use acheron_library::LibraryService;
use async_trait::async_trait;
use tempfile::TempDir;
use tokio::sync::Semaphore;
use uuid::Uuid;

#[derive(Default)]
pub struct FakeMetadata {
    pub titles: Mutex<Vec<TitleDetail>>,
    pub searches: Mutex<Vec<String>>,
    /// Ids found for a translated title, in lower case.
    pub translations: Mutex<Vec<(String, Vec<String>)>>,
    pub is_down: AtomicBool,
}

impl FakeMetadata {
    fn check(&self) -> CoreResult<()> {
        if self.is_down.load(Ordering::SeqCst) {
            return Err(CoreError::Upstream("The addon does not answer".into()));
        }
        Ok(())
    }
}

pub fn title(kind: MediaKind, id: &str, name: &str, year: &str, seasons: &[u32]) -> TitleDetail {
    let episodes = (1..).zip(seasons).flat_map(|(season, count)| {
        (1..=*count).map(move |episode| Episode {
            video_id: format!("{season}:{episode}"),
            season,
            episode,
            name: String::new(),
            overview: None,
            thumbnail: None,
            released_at: None,
        })
    });
    TitleDetail {
        summary: TitleSummary {
            id: id.into(),
            kind,
            name: name.into(),
            poster: Some(format!("poster of {id}")),
            background: None,
            logo: None,
            description: None,
            year: Some(year.into()),
            rating: None,
            genres: Vec::new(),
            traits: acheron_core::media::Traits::default(),
        },
        runtime: None,
        cast: Vec::new(),
        directors: Vec::new(),
        writers: Vec::new(),
        awards: None,
        released_at: None,
        country: None,
        trailer: None,
        episodes: episodes.collect(),
    }
}

#[async_trait]
impl Metadata for FakeMetadata {
    async fn catalogs(&self) -> CoreResult<Vec<CatalogInfo>> {
        unimplemented!()
    }
    async fn catalog(&self, _: &str, _: &CatalogQuery) -> CoreResult<CatalogPage> {
        unimplemented!()
    }
    async fn search(&self, query: &str) -> CoreResult<Vec<TitleSummary>> {
        self.searches.lock().unwrap().push(query.to_owned());
        self.check()?;
        let translations = self.translations.lock().unwrap().clone();
        let titles = self.titles.lock().unwrap();
        if let Some((_, ids)) = translations
            .iter()
            .find(|(name, _)| *name == query.to_lowercase())
        {
            let title = |id: &String| titles.iter().find(|t| t.summary.id == *id).unwrap();
            return Ok(ids.iter().map(|id| title(id).summary.clone()).collect());
        }
        let first_word = query.split(' ').next().unwrap().to_lowercase();
        Ok(titles
            .iter()
            .filter(|t| t.summary.name.to_lowercase().contains(&first_word))
            .map(|t| t.summary.clone())
            .collect())
    }
    async fn title(&self, kind: MediaKind, id: &str) -> CoreResult<TitleDetail> {
        self.check()?;
        self.titles
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.summary.id == id && t.summary.kind == kind)
            .cloned()
            .ok_or_else(|| CoreError::NotFound("Title".into()))
    }
}

pub struct FakePlayer {
    /// Paths that were analysed.
    pub probed: Mutex<Vec<PathBuf>>,
    pub running: AtomicUsize,
    pub most_running: AtomicUsize,
    /// Closed = probes wait.
    pub gate: Semaphore,
}

impl Default for FakePlayer {
    fn default() -> Self {
        Self {
            probed: Mutex::default(),
            running: AtomicUsize::new(0),
            most_running: AtomicUsize::new(0),
            gate: Semaphore::new(1000),
        }
    }
}

#[async_trait]
impl Player for FakePlayer {
    async fn probe(&self, input: &PlaybackInput) -> CoreResult<MediaFacts> {
        let path = match input {
            PlaybackInput::File(path) => path.clone(),
            PlaybackInput::Remote { url, .. } => PathBuf::from(url.path()),
        };
        self.probed.lock().unwrap().push(path.clone());
        let running = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_running.fetch_max(running, Ordering::SeqCst);
        tokio::task::yield_now().await;
        let _open = self.gate.acquire().await.unwrap();
        self.running.fetch_sub(1, Ordering::SeqCst);
        if path.to_string_lossy().contains("broken") {
            return Err(CoreError::Invalid("not a video".into()));
        }
        Ok(MediaFacts {
            duration_secs: Some(60.0),
            video_codec: Some("h264".into()),
            width: Some(1920),
            height: Some(800),
            audio_languages: vec!["de".into()],
        })
    }
    async fn canvas(&self, _: &PlaybackInput) -> CoreResult<Canvas> {
        Ok(Canvas::default())
    }
    async fn look(&self, input: &PlaybackInput) -> CoreResult<Look> {
        let PlaybackInput::File(path) = input else {
            return Err(CoreError::Invalid("no file".into()));
        };
        if path.to_string_lossy().contains("broken") {
            return Err(CoreError::Upstream("no picture".into()));
        }
        let shot = |at_secs| Shot {
            at_secs,
            keyframe: true,
            focus: Some(Focus { x: 60, y: 20 }),
        };
        let scene = |at_secs| {
            let title = None;
            (Scene { at_secs, title }, shot(at_secs))
        };
        Ok(Look {
            canvas: Canvas::default(),
            background: shot(8.0),
            poster: shot(9.0),
            scenes: vec![scene(8.0), scene(20.0)],
        })
    }
    async fn frame(
        &self,
        _: &PlaybackInput,
        _: &Canvas,
        shot: Shot,
        shape: FrameShape,
    ) -> CoreResult<Frame> {
        Ok(Frame {
            bytes: format!("{} {shape:?}", shot.at_secs).into_bytes(),
            focus: shot.focus.unwrap(),
        })
    }
    async fn open(&self, _: PlaybackRequest) -> CoreResult<SessionInfo> {
        unimplemented!()
    }
    async fn info(&self, _: &str, _: Uuid) -> CoreResult<SessionInfo> {
        unimplemented!()
    }
    async fn touch(&self, _: &str, _: Uuid) -> CoreResult<()> {
        unimplemented!()
    }
    async fn close(&self, _: &str, _: Uuid) -> CoreResult<()> {
        unimplemented!()
    }
    async fn file(&self, _: &str, _: Uuid, _: Option<&str>) -> CoreResult<MediaBody> {
        unimplemented!()
    }
    async fn hls(&self, _: &str, _: Uuid, _: &str) -> CoreResult<MediaBody> {
        unimplemented!()
    }
    async fn subtitle(&self, _: &str, _: Uuid, _: u32) -> CoreResult<String> {
        unimplemented!()
    }
    fn active_sessions(&self) -> usize {
        0
    }
}

/// Folders "Movies" and "Series" with a library on top.
pub struct Fixture {
    pub dir: TempDir,
    pub store: Arc<MemoryStore>,
    pub metadata: Arc<FakeMetadata>,
    pub player: Arc<FakePlayer>,
    pub library: LibraryService,
    pub config: LibraryConfig,
}

impl Fixture {
    pub fn new() -> Self {
        Self::with_interval(60)
    }

    /// Interval in minutes.
    pub fn with_interval(scan_interval_minutes: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folders = ["Movies", "Series"].map(|name| {
            let path = dir.path().join(name);
            fs::create_dir(&path).unwrap();
            LibraryFolder {
                name: name.into(),
                path,
            }
        });
        let config = LibraryConfig {
            folders: folders.into(),
            scan_interval_minutes,
        };
        let store = Arc::new(MemoryStore::new());
        let metadata = Arc::new(FakeMetadata::default());
        let player = Arc::new(FakePlayer::default());
        let library = LibraryService::new(
            &config,
            None,
            store.clone(),
            metadata.clone(),
            player.clone(),
        );
        Self {
            dir,
            store,
            metadata,
            player,
            library,
            config,
        }
    }

    /// A new service on the same folders and database.
    pub fn restarted(&self) -> LibraryService {
        LibraryService::new(
            &self.config,
            None,
            self.store.clone(),
            self.metadata.clone(),
            self.player.clone(),
        )
    }

    pub fn know(&self, titles: impl IntoIterator<Item = TitleDetail>) {
        self.metadata.titles.lock().unwrap().extend(titles);
    }

    pub fn translate(&self, name: &str, ids: &[&str]) {
        let ids = ids.iter().map(ToString::to_string).collect();
        let mut translations = self.metadata.translations.lock().unwrap();
        translations.push((name.to_lowercase(), ids));
    }

    pub fn path(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    /// The size makes the file distinguishable; it was last changed `size` hours ago.
    pub fn add(&self, path: &str, size: u32) {
        let age = Duration::from_secs(3600) * size;
        write(&self.path(path), size, SystemTime::now() - age);
    }

    pub fn rename(&self, from: &str, to: &str) {
        let to = self.path(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(self.path(from), to).unwrap();
    }

    pub async fn scan(&self) -> ScanStatus {
        self.library.start_scan().await.unwrap();
        self.finished().await
    }

    pub async fn finished(&self) -> ScanStatus {
        wait_for(async || !self.library.status().await.running).await;
        self.library.status().await
    }

    pub async fn files(&self) -> Vec<LibraryFile> {
        self.store.library_files().await.unwrap()
    }

    pub async fn paths(&self) -> Vec<String> {
        self.files().await.into_iter().map(|f| f.path).collect()
    }

    pub async fn file(&self, path: &str) -> LibraryFile {
        let files = self.files().await;
        files.into_iter().find(|f| f.path == path).unwrap()
    }

    pub fn probe_count(&self) -> usize {
        self.player.probed.lock().unwrap().len()
    }
}

pub fn write(path: &Path, size: u32, modified: SystemTime) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = File::create(path).unwrap();
    file.set_len(size.into()).unwrap();
    file.set_modified(modified).unwrap();
}

pub async fn wait_for(condition: impl AsyncFn() -> bool) {
    for _ in 0..500 {
        if condition().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("condition not met within 5 seconds");
}
