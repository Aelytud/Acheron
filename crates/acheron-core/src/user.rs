//! State of a person: progress, watchlist, preferences. Keyed by `Principal::subject`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::media::{MediaKind, TitleSummary};

/// Share of a title after which it counts as watched.
pub const WATCHED_AT: f64 = 0.92;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub title_id: String,
    pub kind: MediaKind,
    /// Equal to `title_id` for movies.
    pub video_id: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub name: String,
    pub episode_name: Option<String>,
    pub poster: Option<String>,
    pub background: Option<String>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub watched: bool,
    /// Source used last, to pick a similar one for the next episode.
    pub binge_group: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl Progress {
    /// True once the credits are likely reached.
    pub fn is_finished(position_secs: f64, duration_secs: f64) -> bool {
        duration_secs > 0.0 && position_secs / duration_secs >= WATCHED_AT
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchlistEntry {
    pub title: TitleSummary,
    pub added_at: DateTime<Utc>,
}

/// "Like" or "Not for me".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opinion {
    pub title_id: String,
    pub kind: MediaKind,
    pub liked: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Preferences {
    /// ISO 639-1 codes, most wanted first.
    pub audio_languages: Vec<String>,
    pub subtitle_languages: Vec<String>,
    /// Show subtitles even if the audio is in a wanted language.
    pub subtitles_always: bool,
    pub autoplay_next: bool,
    /// `None` = no limit.
    pub max_height: Option<u32>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            audio_languages: vec!["de".into(), "en".into()],
            subtitle_languages: vec!["de".into(), "en".into()],
            subtitles_always: false,
            autoplay_next: true,
            max_height: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiToken {
    pub id: uuid::Uuid,
    pub name: String,
    /// First characters of the token, to recognise it in a list.
    pub token_prefix: String,
    /// Permissions the token is limited to, `None` = everything its owner may do.
    pub scopes: Option<Vec<String>>,
    pub created_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}
