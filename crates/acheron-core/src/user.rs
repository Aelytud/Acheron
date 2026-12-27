//! State of a person: progress, watchlist, preferences. Keyed by [`person_key`].

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::media::{MediaKind, TitleSummary};

/// People that one account can hold, the first one included.
pub const MAX_PEOPLE: usize = 6;
/// Colours to choose from; the web app knows how they look.
pub const PERSON_COLORS: u8 = 6;

/// One of the people behind an account. The first one has the nil id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: uuid::Uuid,
    pub name: String,
    pub color: u8,
}

/// Under which user the state of a person is stored; the first one has that of the account.
pub fn person_key(subject: &str, person: uuid::Uuid) -> String {
    if person.is_nil() {
        subject.to_owned()
    } else {
        format!("{subject}/person/{person}")
    }
}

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

/// A title of which something was played.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenTitle {
    /// The entry played last.
    pub latest: Progress,
    /// Videos watched to the end; for a movie 0 or 1.
    pub watched: u32,
}

/// From the best to the worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    S,
    A,
    B,
    C,
    D,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TierTitle {
    pub id: String,
    pub kind: MediaKind,
    pub name: String,
    pub poster: Option<String>,
    pub tier: Tier,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TierList {
    /// In the order the person chose.
    pub titles: Vec<TierTitle>,
    pub share: Option<uuid::Uuid>,
    pub owner_name: String,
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
    /// ISO 639-1 codes, most wanted first; [`ACCOUNT_LANGUAGE`] stands for that of the account.
    pub audio_languages: Vec<String>,
    /// Empty = the same as for the audio.
    pub subtitle_languages: Vec<String>,
    pub subtitles: SubtitleMode,
    pub autoplay_next: bool,
    /// `None` = no limit.
    pub max_height: Option<u32>,
}

/// In a list of languages: whatever language the account has.
pub const ACCOUNT_LANGUAGE: &str = "auto";

/// When subtitles start by themselves. Forced ones (signs, foreign dialogue) always do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubtitleMode {
    #[default]
    Off,
    /// The audio is in none of the wanted languages.
    Foreign,
    Always,
}

impl Preferences {
    /// The wanted audio languages, with `account` where the person left it to the account.
    pub fn audio_for(&self, account: &str) -> Vec<String> {
        let mut wanted: Vec<String> = Vec::new();
        for language in &self.audio_languages {
            let language = match language.as_str() {
                ACCOUNT_LANGUAGE => account,
                code => code,
            };
            if !wanted.iter().any(|w| w == language) {
                wanted.push(language.to_owned());
            }
        }
        if wanted.is_empty() {
            wanted.push(account.to_owned());
        }
        wanted
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            audio_languages: vec![ACCOUNT_LANGUAGE.into()],
            subtitle_languages: Vec::new(),
            subtitles: SubtitleMode::Off,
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
