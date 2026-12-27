//! Playback sessions: how a source reaches the browser.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::media::{Focus, ImageSlot, Scene};
use crate::stream::ExternalSubtitle;

/// What the browser can decode, measured with `MediaSource.isTypeSupported`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientCapabilities {
    /// ffmpeg codec names: `h264`, `hevc`, `av1`, `vp9`.
    pub video_codecs: Vec<String>,
    /// ffmpeg codec names: `aac`, `ac3`, `eac3`, `opus`, `flac`, `mp3`.
    pub audio_codecs: Vec<String>,
    pub hdr: bool,
    pub max_height: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMode {
    /// The file is relayed unchanged with range requests.
    Direct,
    /// HLS, video copied (audio may be converted).
    Remux,
    /// HLS, video converted to H.264.
    Transcode,
}

/// Input of a session. Remote headers are passed to ffmpeg and to the relay.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackInput {
    Remote {
        url: Url,
        headers: Vec<(String, String)>,
    },
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackRequest {
    /// `Principal::subject`; only the owner may read the session.
    pub owner: String,
    pub input: PlaybackInput,
    /// Size the source was announced with. Source services answer with a short notice video when
    /// the file is not available; the player recognises it by the size.
    pub announced_bytes: Option<u64>,
    pub external_subtitles: Vec<ExternalSubtitle>,
    pub capabilities: ClientCapabilities,
    /// Second of the title at which playback starts. Seeking outside the buffered part of an HLS
    /// session opens a new session at the new position.
    pub start_secs: f64,
    /// Stream index of the audio track, `None` = best match for `preferred_languages`.
    pub audio_index: Option<u32>,
    /// ISO 639 codes, most wanted first.
    pub preferred_languages: Vec<String>,
    /// Releases often claim a language they do not hold. If it is missing here the source does not
    /// open, with [`CoreError::NotFound`](crate::CoreError::NotFound).
    pub required_language: Option<String>,
    /// Limits the height, e.g. for mobile data; forces a transcode if the source is larger.
    pub max_height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrack {
    pub index: u32,
    pub language: Option<String>,
    pub label: String,
    pub codec: String,
    pub channels: u32,
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    /// Position in the list; the text is served as WebVTT, times relative to second 0 of the
    /// media element.
    pub id: u32,
    pub language: Option<String>,
    pub label: String,
    pub forced: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub title: Option<String>,
    pub start_secs: f64,
    pub end_secs: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: Uuid,
    pub mode: PlaybackMode,
    pub duration_secs: Option<f64>,
    /// Title second that is second 0 of the media element. Always 0 for `direct`.
    pub offset_secs: f64,
    pub video_codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub hdr: bool,
    pub audio_index: Option<u32>,
    pub audio_tracks: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
    pub chapters: Vec<Chapter>,
    pub created_at: DateTime<Utc>,
}

/// Technical facts of a file, read with ffprobe.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaFacts {
    pub duration_secs: Option<f64>,
    pub video_codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub audio_languages: Vec<String>,
}

/// The visible part of the pictures of a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Canvas {
    /// Black bars that belong to the file, as shares of width and height.
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    /// Transfer function of an HDR picture, as ffmpeg calls it.
    pub hdr: Option<String>,
    pub interlaced: bool,
    pub duration_secs: Option<f64>,
}

/// Where a picture is taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub at_secs: f64,
    /// The keyframe before the time, which is sharper and quicker to reach than the exact picture.
    pub keyframe: bool,
    /// Looked for in the picture if it is not known.
    pub focus: Option<Focus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameShape {
    Poster,
    Background,
    /// Small and wide, for a row of scenes.
    Scene,
}

impl From<ImageSlot> for FrameShape {
    fn from(slot: ImageSlot) -> Self {
        match slot {
            ImageSlot::Poster => Self::Poster,
            ImageSlot::Background => Self::Background,
        }
    }
}

/// A picture as JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub bytes: Vec<u8>,
    pub focus: Focus,
}

/// The best pictures of a video.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub canvas: Canvas,
    pub background: Shot,
    pub poster: Shot,
    /// In the order of the video; empty for a very short one.
    pub scenes: Vec<(Scene, Shot)>,
}
