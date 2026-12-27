//! Traits between the building blocks.

use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::media::{
    CatalogInfo, CatalogPage, CatalogQuery, FileMatch, FileScenes, ImageSlot, LibraryFile,
    MediaKind, ScanStatus, TitleDetail, TitleEdit, TitleExtra, TitleImage, TitleSummary,
};
use crate::playback::{
    Canvas, Frame, FrameShape, Look, MediaFacts, PlaybackInput, PlaybackRequest, SessionInfo, Shot,
};
use crate::stream::{ResolvedStream, StreamList};
use crate::user::{
    ApiToken, Opinion, Person, Preferences, Progress, SeenTitle, TierList, TierTitle,
    WatchlistEntry,
};

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("{0} not found")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
    /// AIOStreams or a metadata addon failed. The text is shown to the user: no URLs, no secrets.
    #[error("{0}")]
    Upstream(String),
    /// Something is not configured or at its limit.
    #[error("{0}")]
    Unavailable(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

pub type CoreResult<T> = Result<T, CoreError>;

/// Catalogs and title data (Stremio addons).
#[async_trait]
pub trait Metadata: Send + Sync {
    async fn catalogs(&self) -> CoreResult<Vec<CatalogInfo>>;
    async fn catalog(&self, id: &str, query: &CatalogQuery) -> CoreResult<CatalogPage>;
    /// Searches all searchable catalogs, without duplicates, best matches first.
    async fn search(&self, query: &str) -> CoreResult<Vec<TitleSummary>>;
    async fn title(&self, kind: MediaKind, id: &str) -> CoreResult<TitleDetail>;
}

/// Playable sources (AIOStreams).
#[async_trait]
pub trait StreamSource: Send + Sync {
    /// False without URL and credentials; the rest of the app keeps working with the library.
    fn is_configured(&self) -> bool;
    async fn streams(&self, kind: MediaKind, video_id: &str) -> CoreResult<StreamList>;
    /// Looks up a stream listed earlier. `NotFound` once it left the cache: list again.
    async fn resolve(&self, stream_id: &str) -> CoreResult<ResolvedStream>;
    /// Version of the instance, for the status page.
    async fn check(&self) -> CoreResult<String>;
}

/// A file served to the browser.
pub struct MediaBody {
    pub status: u16,
    pub content_type: String,
    pub content_length: Option<u64>,
    pub content_range: Option<String>,
    pub accept_ranges: bool,
    pub body: futures_util::stream::BoxStream<'static, std::io::Result<Bytes>>,
}

/// Every method checks the owner and answers `NotFound` for sessions of others.
#[async_trait]
pub trait Player: Send + Sync {
    async fn open(&self, request: PlaybackRequest) -> CoreResult<SessionInfo>;
    async fn info(&self, owner: &str, id: Uuid) -> CoreResult<SessionInfo>;
    /// Keeps the session alive; without a sign of life it ends after the idle timeout.
    async fn touch(&self, owner: &str, id: Uuid) -> CoreResult<()>;
    async fn close(&self, owner: &str, id: Uuid) -> CoreResult<()>;
    /// `direct` sessions. `range` is the raw `Range` header.
    async fn file(&self, owner: &str, id: Uuid, range: Option<&str>) -> CoreResult<MediaBody>;
    /// HLS sessions: `index.m3u8`, `init.mp4`, `00001.m4s`. Waits for a segment being written.
    async fn hls(&self, owner: &str, id: Uuid, name: &str) -> CoreResult<MediaBody>;
    /// WebVTT with times relative to second 0 of the media element.
    async fn subtitle(&self, owner: &str, id: Uuid, track: u32) -> CoreResult<String>;
    async fn probe(&self, input: &PlaybackInput) -> CoreResult<MediaFacts>;
    /// Finds black bars and what else [`Self::frame`] has to know about the file.
    async fn canvas(&self, input: &PlaybackInput) -> CoreResult<Canvas>;
    /// Looks through the video for its best pictures. Takes a while.
    async fn look(&self, input: &PlaybackInput) -> CoreResult<Look>;
    /// A picture without black bars, cut to the shape around its focus.
    async fn frame(
        &self,
        input: &PlaybackInput,
        canvas: &Canvas,
        shot: Shot,
        shape: FrameShape,
    ) -> CoreResult<Frame>;
    fn active_sessions(&self) -> usize;
}

#[async_trait]
pub trait Library: Send + Sync {
    fn is_configured(&self) -> bool;
    /// Starts a scan in the background; `Conflict` while one is running.
    async fn start_scan(&self) -> CoreResult<()>;
    async fn status(&self) -> ScanStatus;
    /// Takes pictures out of the files of titles that have none, in the background.
    fn look_for_pictures(&self);
    /// Sets the match by hand and locks it.
    async fn set_match(&self, file: Uuid, new: FileMatch) -> CoreResult<LibraryFile>;
    /// Where the file is played from. A path is guaranteed to be inside the folder even with
    /// symlinks.
    async fn resolve(&self, file: &LibraryFile) -> CoreResult<PlaybackInput>;
}

#[async_trait]
pub trait Store: Send + Sync {
    // Progress and history
    async fn save_progress(&self, user: &str, progress: &Progress) -> CoreResult<()>;
    /// All entries of one title.
    async fn title_progress(&self, user: &str, title_id: &str) -> CoreResult<Vec<Progress>>;
    /// Latest entry per title, newest first, without hidden titles.
    async fn recent_progress(&self, user: &str, limit: u32) -> CoreResult<Vec<Progress>>;
    /// Everything that was ever played, played last first, hidden titles as well.
    async fn seen_titles(&self, user: &str) -> CoreResult<Vec<SeenTitle>>;

    /// Empty for whoever has none yet.
    async fn tier_list(&self, user: &str) -> CoreResult<TierList>;
    /// Keeps whether it is shared.
    async fn save_tiers(&self, user: &str, titles: &[TierTitle]) -> CoreResult<()>;
    /// `None` ends the sharing; the link is never valid again.
    async fn share_tiers(&self, user: &str, share: Option<Uuid>, name: &str) -> CoreResult<()>;
    async fn shared_tiers(&self, share: Uuid) -> CoreResult<TierList>;
    /// Leaves the title out of `recent_progress` until it has an entry newer than `at`. Changes
    /// no entry.
    async fn hide_from_continue(
        &self,
        user: &str,
        title_id: &str,
        at: DateTime<Utc>,
    ) -> CoreResult<()>;
    /// Every entry, newest first, older than `before`.
    async fn history(
        &self,
        user: &str,
        before: Option<DateTime<Utc>>,
        limit: u32,
    ) -> CoreResult<Vec<Progress>>;
    /// `video_id = None` removes the whole title.
    async fn delete_progress(
        &self,
        user: &str,
        title_id: &str,
        video_id: Option<&str>,
    ) -> CoreResult<()>;

    // Watchlist
    async fn watchlist(&self, user: &str) -> CoreResult<Vec<WatchlistEntry>>;
    async fn add_to_watchlist(
        &self,
        user: &str,
        title: &TitleSummary,
    ) -> CoreResult<WatchlistEntry>;
    async fn remove_from_watchlist(&self, user: &str, title_id: &str) -> CoreResult<()>;

    // Preferences (defaults if none are stored)
    async fn preferences(&self, user: &str) -> CoreResult<Preferences>;
    async fn save_preferences(&self, user: &str, prefs: &Preferences) -> CoreResult<()>;

    // Library
    // Missing files are only visible to `library_files_with_missing`.
    async fn library_files(&self) -> CoreResult<Vec<LibraryFile>>;
    async fn library_files_with_missing(&self) -> CoreResult<Vec<LibraryFile>>;
    async fn library_file(&self, id: Uuid) -> CoreResult<LibraryFile>;
    async fn title_files(&self, title_id: &str) -> CoreResult<Vec<LibraryFile>>;
    /// Insert or replace, keyed by `(folder, path)`.
    async fn upsert_library_file(&self, file: &LibraryFile) -> CoreResult<()>;
    /// Sets `missing_since` where it is not set yet; an upsert with `None` brings a file back.
    async fn mark_library_files_missing(
        &self,
        ids: &[Uuid],
        since: DateTime<Utc>,
    ) -> CoreResult<()>;
    async fn remove_library_files(&self, ids: &[Uuid]) -> CoreResult<()>;

    // What people added to library titles
    /// Every title with an edit or a picture, ordered by title id.
    async fn title_extras(&self) -> CoreResult<Vec<TitleExtra>>;
    async fn title_extra(&self, title_id: &str) -> CoreResult<TitleExtra>;
    /// An empty edit removes it.
    async fn save_title_edit(&self, title_id: &str, edit: &TitleEdit) -> CoreResult<()>;
    async fn title_image(&self, title_id: &str, slot: ImageSlot) -> CoreResult<TitleImage>;
    /// An automatic picture never replaces one chosen by a person.
    async fn save_title_image(
        &self,
        title_id: &str,
        slot: ImageSlot,
        image: &TitleImage,
    ) -> CoreResult<()>;
    async fn remove_title_image(&self, title_id: &str, slot: ImageSlot) -> CoreResult<()>;

    // Scenes of files
    /// Files whose scenes were taken, with the time of the file then.
    async fn files_with_scenes(&self) -> CoreResult<Vec<(Uuid, DateTime<Utc>)>>;
    async fn scenes(&self, files: &[Uuid]) -> CoreResult<Vec<FileScenes>>;
    /// JPEG of a scene, by its place in the list.
    async fn scene_picture(&self, file: Uuid, place: u16) -> CoreResult<Vec<u8>>;
    /// Replaces the scenes of the file; one picture for each scene.
    async fn save_scenes(&self, scenes: &FileScenes, pictures: &[Vec<u8>]) -> CoreResult<()>;

    // Opinions, newest first
    /// Folder and group of every grant, in this order.
    async fn folder_groups(&self) -> CoreResult<Vec<(String, String)>>;
    /// Folders that at least one of the groups may see.
    async fn folders_of(&self, groups: &[String]) -> CoreResult<Vec<String>>;
    async fn save_folder_groups(&self, folder: &str, groups: &[String]) -> CoreResult<()>;

    /// The stored people of an account, oldest first. The first person is among them only if it
    /// was changed.
    async fn people(&self, subject: &str) -> CoreResult<Vec<Person>>;
    /// Adds or changes one. A conflict once there are [`crate::user::MAX_PEOPLE`].
    async fn save_person(&self, subject: &str, person: &Person) -> CoreResult<()>;
    /// With everything that is stored for the person.
    async fn remove_person(&self, subject: &str, id: Uuid) -> CoreResult<()>;

    async fn opinions(&self, user: &str) -> CoreResult<Vec<Opinion>>;
    async fn save_opinion(&self, user: &str, opinion: &Opinion) -> CoreResult<()>;
    async fn remove_opinion(&self, user: &str, title_id: &str) -> CoreResult<()>;

    // API tokens (only the SHA-256 hash is stored)
    async fn list_tokens(&self, user: &str) -> CoreResult<Vec<ApiToken>>;
    async fn create_token(
        &self,
        user: &str,
        token: &ApiToken,
        hash: &str,
        principal: &serde_json::Value,
    ) -> CoreResult<()>;
    async fn delete_token(&self, user: &str, id: Uuid) -> CoreResult<()>;
    /// Principal of a valid, unexpired token; also updates `last_used_at`.
    async fn find_token(&self, hash: &str) -> CoreResult<Option<serde_json::Value>>;
}
