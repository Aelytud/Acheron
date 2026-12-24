//! Sources a title can be played from.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamOrigin {
    /// A file of the local library.
    Library,
    /// A result of AIOStreams.
    Remote,
}

/// What the browser learns about a source. Never contains the upstream URL: it carries the
/// credentials of the debrid or usenet account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    /// Opaque; valid for the lifetime of the server cache.
    pub id: String,
    pub origin: StreamOrigin,
    pub filename: Option<String>,
    /// `2160p`, `1080p`, ...
    pub resolution: Option<String>,
    /// `BluRay`, `WEB-DL`, ...
    pub quality: Option<String>,
    /// `HEVC`, `AVC`, `AV1`, ...
    pub encode: Option<String>,
    pub visual_tags: Vec<String>,
    pub audio_tags: Vec<String>,
    pub languages: Vec<String>,
    pub size_bytes: Option<u64>,
    pub addon: Option<String>,
    pub service: Option<String>,
    /// Ready at the service, starts at once.
    pub cached: Option<bool>,
    /// Same value = same kind of source; used to pick the source of the next episode.
    pub binge_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamLocation {
    Remote {
        url: Url,
        headers: BTreeMap<String, String>,
    },
    Library {
        file_id: Uuid,
    },
}

/// Full source, server side only (deliberately not `Serialize`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedStream {
    pub info: StreamInfo,
    pub location: StreamLocation,
    pub subtitles: Vec<ExternalSubtitle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSubtitle {
    pub url: Url,
    pub language: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamList {
    /// In the order of AIOStreams, which already applies the filters and sorting of its config.
    pub streams: Vec<ResolvedStream>,
    /// Messages of addons that failed, shown below the list.
    pub errors: Vec<String>,
}
