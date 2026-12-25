//! Titles, episodes, catalogs and files of the local library.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Prefix of the title id of a library file that is not matched to a known title.
pub const LOCAL_PREFIX: &str = "local:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Movie,
    Series,
}

impl MediaKind {
    /// Name used in Stremio URLs, the database and the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "movie" => Some(Self::Movie),
            "series" | "anime" => Some(Self::Series),
            _ => None,
        }
    }
}

/// Title as shown on a poster.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleSummary {
    /// Id of the metadata addon (`tt0944947`, `kitsu:1`) or `local:<file id>`.
    pub id: String,
    pub kind: MediaKind,
    pub name: String,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub logo: Option<String>,
    pub description: Option<String>,
    /// `2011`, `2011-2019` or `since 2019`.
    pub year: Option<String>,
    pub rating: Option<f32>,
    pub genres: Vec<String>,
    /// For the recommendations only, never sent to the browser.
    #[serde(skip)]
    pub traits: Traits,
}

/// What a catalog says about a title beyond the poster.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Traits {
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    pub countries: Vec<String>,
    pub minutes: Option<u16>,
}

/// What a person wrote about a title of the library. Empty fields leave the original.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TitleEdit {
    pub name: Option<String>,
    pub year: Option<String>,
    pub description: Option<String>,
    pub rating: Option<f32>,
    pub runtime: Option<String>,
    pub country: Option<String>,
    pub genres: Vec<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSlot {
    Poster,
    Background,
}

impl ImageSlot {
    pub const ALL: [Self; 2] = [Self::Poster, Self::Background];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Poster => "poster",
            Self::Background => "background",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.as_str() == s)
    }
}

/// Raised when the search for pictures in videos gets better.
pub const PICTURE_REVISION: i16 = 3;

/// The point of a picture that stays visible when it is cut to another shape, in percent from the
/// left and from the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub x: u8,
    pub y: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleImage {
    pub content_type: String,
    pub bytes: Vec<u8>,
    /// Taken by a scan, not chosen by a person.
    pub automatic: bool,
    pub focus: Option<Focus>,
    /// Of the way automatic pictures are taken; those of an older one are taken again.
    pub revision: i16,
    pub updated_at: DateTime<Utc>,
}

/// A stored picture without its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    pub slot: ImageSlot,
    pub automatic: bool,
    pub focus: Option<Focus>,
    pub revision: i16,
    pub updated_at: DateTime<Utc>,
}

/// A place in a video with its picture.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub at_secs: f64,
    /// Name of the chapter, if the file has chapters.
    pub title: Option<String>,
}

/// The scenes of a file, taken by a scan. A file without any keeps an empty list, so that it is
/// not looked at again.
#[derive(Debug, Clone, PartialEq)]
pub struct FileScenes {
    pub file_id: Uuid,
    /// Of the file at that time.
    pub modified_at: DateTime<Utc>,
    pub scenes: Vec<Scene>,
}

/// Everything stored about one title besides its files.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TitleExtra {
    pub title_id: String,
    pub edit: TitleEdit,
    pub images: Vec<ImageInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleDetail {
    #[serde(flatten)]
    pub summary: TitleSummary,
    pub runtime: Option<String>,
    pub cast: Vec<String>,
    pub directors: Vec<String>,
    pub writers: Vec<String>,
    pub country: Option<String>,
    pub awards: Option<String>,
    /// First shown on this day.
    pub released_at: Option<DateTime<Utc>>,
    /// YouTube id of the trailer.
    pub trailer: Option<String>,
    /// Empty for movies; ordered by season (specials = season 0 last), then episode.
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    /// Stremio video id, e.g. `tt0944947:1:1`; passed unchanged to the stream source.
    pub video_id: String,
    pub season: u32,
    pub episode: u32,
    pub name: String,
    pub overview: Option<String>,
    pub thumbnail: Option<String>,
    pub released_at: Option<DateTime<Utc>>,
}

/// A browsable list offered by a metadata addon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogInfo {
    /// Stable id across addons: `<addon id>/<upstream type>/<catalog id>`, URL-safe base64 without padding.
    pub id: String,
    pub kind: MediaKind,
    pub name: String,
    pub genres: Vec<String>,
    /// The addon refuses the catalog without a genre.
    pub genre_required: bool,
    pub searchable: bool,
    pub paged: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct CatalogQuery {
    pub genre: Option<String>,
    pub skip: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    pub items: Vec<TitleSummary>,
    /// Value for `skip` of the next page, `None` on the last one.
    pub next_skip: Option<u32>,
}

/// A media file found in one of the configured library folders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFile {
    pub id: Uuid,
    /// Name of the configured folder.
    pub folder: String,
    /// Path relative to the folder, never the absolute path of the server.
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: DateTime<Utc>,
    pub added_at: DateTime<Utc>,
    pub duration_secs: Option<f64>,
    pub resolution: Option<String>,
    pub video_codec: Option<String>,
    pub audio_languages: Vec<String>,
    /// What the file name says.
    pub parsed_name: String,
    pub parsed_year: Option<u16>,
    pub kind: MediaKind,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Matched title; `None` while unmatched.
    pub title_id: Option<String>,
    /// Name and poster of the matched title, stored so that lists need no metadata request.
    pub title_name: Option<String>,
    pub title_poster: Option<String>,
    /// Set by a person: a scan never changes the match again.
    pub match_locked: bool,
    /// Since when scans do not find the file. It is hidden meanwhile and keeps its id and match,
    /// because its disk may only be away.
    #[serde(skip)]
    pub missing_since: Option<DateTime<Utc>>,
}

impl LibraryFile {
    /// Title id used for progress and URLs, also for unmatched files.
    pub fn effective_title_id(&self) -> String {
        self.title_id
            .clone()
            .unwrap_or_else(|| format!("{LOCAL_PREFIX}{}", self.id))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    pub running: bool,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub files_seen: u64,
    pub files_total: Option<u64>,
    pub added: u64,
    /// Files that this scan no longer found.
    pub removed: u64,
    pub unmatched: u64,
    /// Problems in words a person can act on, e.g. a folder that is not mounted.
    pub errors: Vec<String>,
}

/// New match of a library file, set by a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileMatch {
    pub kind: MediaKind,
    /// `None` removes the match and keeps the file unmatched.
    pub title_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Undoes a match set by hand: the other fields are ignored, the file is unlocked and matched
    /// by its name again.
    #[serde(default)]
    pub automatic: bool,
}
