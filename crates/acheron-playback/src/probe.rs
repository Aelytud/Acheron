//! ffprobe: what is inside a source.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use acheron_core::playback::{AudioTrack, Chapter, MediaFacts, PlaybackInput};
use acheron_core::{CoreError, CoreResult};
use serde::Deserialize;
use tokio::io::AsyncReadExt;

use crate::{args, process};
use acheron_core::language;

/// More than any real file needs; protects the memory from a hostile one.
const MAX_OUTPUT: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Mp4,
    Webm,
    /// Not playable in a browser without repackaging.
    Other,
}

impl Container {
    pub fn content_type(self) -> &'static str {
        match self {
            Self::Webm => "video/webm",
            Self::Mp4 | Self::Other => "video/mp4",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoStream {
    pub index: u32,
    pub codec: String,
    pub codec_tag: String,
    pub pixel_format: String,
    pub width: u32,
    pub height: u32,
    /// Transfer function of an HDR picture, as ffmpeg calls it.
    pub hdr: Option<&'static str>,
    pub interlaced: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub track: AudioTrack,
    pub commentary: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleStream {
    pub index: u32,
    pub language: Option<String>,
    pub label: String,
    pub forced: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub container: Container,
    pub size_bytes: Option<u64>,
    pub duration_secs: Option<f64>,
    pub video: Option<VideoStream>,
    pub audio: Vec<AudioStream>,
    /// Text subtitles only; pictures (PGS, `VobSub`) cannot become WebVTT.
    pub subtitles: Vec<SubtitleStream>,
    pub chapters: Vec<Chapter>,
}

impl Media {
    pub fn facts(&self) -> MediaFacts {
        let mut audio_languages: Vec<String> = Vec::new();
        for language in self.audio.iter().filter_map(|a| a.track.language.as_ref()) {
            if !audio_languages.contains(language) {
                audio_languages.push(language.clone());
            }
        }
        MediaFacts {
            duration_secs: self.duration_secs,
            video_codec: self.video.as_ref().map(|v| v.codec.clone()),
            width: self.video.as_ref().map(|v| v.width),
            height: self.video.as_ref().map(|v| v.height),
            audio_languages,
        }
    }
}

pub async fn probe(ffprobe: &Path, input: &PlaybackInput, timeout: Duration) -> CoreResult<Media> {
    let mut arguments: Vec<OsString> = [
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-show_chapters",
    ]
    .map(OsString::from)
    .into();
    arguments.extend(args::input(input)?);

    let run = async {
        let mut child = process::command(ffprobe, &arguments)
            .spawn()
            .map_err(|e| anyhow::anyhow!("cannot start ffprobe: {e}"))?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let mut json = Vec::new();
        let (read, errors) = tokio::join!(
            async {
                match stdout {
                    Some(out) => out.take(MAX_OUTPUT).read_to_end(&mut json).await,
                    None => Ok(0),
                }
            },
            async {
                match stderr {
                    Some(err) => process::tail(err).await,
                    None => String::new(),
                }
            }
        );
        read.map_err(anyhow::Error::from)?;
        let status = child.wait().await.map_err(anyhow::Error::from)?;
        if !status.success() {
            tracing::warn!(%status, errors, "ffprobe failed");
            return Err(CoreError::Upstream("The source could not be read.".into()));
        }
        Ok(json)
    };
    let json = tokio::time::timeout(timeout, run)
        .await
        .map_err(|_| CoreError::Upstream("The source did not answer in time.".into()))??;
    parse(&json, input)
}

#[derive(Deserialize)]
struct Output {
    #[serde(default)]
    streams: Vec<Stream>,
    #[serde(default)]
    chapters: Vec<RawChapter>,
    #[serde(default)]
    format: Format,
}

#[derive(Deserialize, Default)]
struct Format {
    #[serde(default, rename = "format_name")]
    name: String,
    duration: Option<String>,
    size: Option<String>,
}

#[derive(Deserialize)]
struct RawChapter {
    start_time: Option<String>,
    end_time: Option<String>,
    #[serde(default)]
    tags: HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Stream {
    index: u32,
    codec_type: String,
    codec_name: String,
    codec_tag_string: String,
    pix_fmt: String,
    width: u32,
    height: u32,
    color_transfer: String,
    field_order: String,
    channels: u32,
    duration: Option<String>,
    disposition: HashMap<String, i64>,
    tags: HashMap<String, String>,
}

impl Stream {
    fn is(&self, disposition: &str) -> bool {
        self.disposition.get(disposition).is_some_and(|v| *v != 0)
    }

    fn title(&self) -> Option<String> {
        tag(&self.tags, "title")
    }

    fn language(&self) -> Option<String> {
        tag(&self.tags, "language").and_then(|l| language::normalize(&l))
    }

    fn title_mentions(&self, word: &str) -> bool {
        self.title()
            .is_some_and(|t| t.to_ascii_lowercase().contains(word))
    }
}

fn tag(tags: &HashMap<String, String>, name: &str) -> Option<String> {
    tags.iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| {
            let clean: String = value.chars().filter(|c| !c.is_control()).take(80).collect();
            clean.trim().to_owned()
        })
        .filter(|value| !value.is_empty())
}

/// Many files name their chapters by when they begin, `00:12:30.000`: that is no name.
fn is_time(title: &str) -> bool {
    title.contains(':')
        && title
            .chars()
            .all(|c| c.is_ascii_digit() || ":.,; ".contains(c))
}

fn seconds(value: Option<&String>) -> Option<f64> {
    value
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
}

fn parse(json: &[u8], input: &PlaybackInput) -> CoreResult<Media> {
    let output: Output = serde_json::from_slice(json)
        .map_err(|_| CoreError::Upstream("The source could not be read.".into()))?;
    let of_type = |kind: &'static str| output.streams.iter().filter(move |s| s.codec_type == kind);

    // Cover pictures are video streams too.
    let video = of_type("video")
        .find(|s| !s.is("attached_pic") && s.width > 0)
        .map(|s| VideoStream {
            index: s.index,
            codec: s.codec_name.clone(),
            codec_tag: s.codec_tag_string.clone(),
            pixel_format: s.pix_fmt.clone(),
            width: s.width,
            height: s.height,
            hdr: match s.color_transfer.as_str() {
                "smpte2084" => Some("smpte2084"),
                "arib-std-b67" => Some("arib-std-b67"),
                _ => None,
            },
            interlaced: matches!(s.field_order.as_str(), "tt" | "bb" | "tb" | "bt"),
        });

    let audio_streams: Vec<&Stream> = of_type("audio").filter(|s| s.channels > 0).collect();
    let audio_labels = unique(
        &audio_streams
            .iter()
            .enumerate()
            .map(|(n, s)| (audio_label(s, n), s.title()))
            .collect::<Vec<_>>(),
    );
    let audio = audio_streams
        .iter()
        .zip(audio_labels)
        .map(|(s, label)| AudioStream {
            track: AudioTrack {
                index: s.index,
                language: s.language(),
                label,
                codec: s.codec_name.clone(),
                channels: s.channels,
                default: s.is("default"),
            },
            commentary: is_commentary(s),
        })
        .collect();

    let subtitle_streams: Vec<&Stream> = of_type("subtitle")
        .filter(|s| {
            matches!(
                s.codec_name.as_str(),
                "subrip" | "ass" | "ssa" | "mov_text" | "webvtt" | "text"
            )
        })
        .collect();
    let subtitle_labels = unique(
        &subtitle_streams
            .iter()
            .enumerate()
            .map(|(n, s)| (subtitle_stream_label(s, n), s.title()))
            .collect::<Vec<_>>(),
    );
    let subtitles = subtitle_streams
        .iter()
        .zip(subtitle_labels)
        .map(|(s, label)| SubtitleStream {
            index: s.index,
            language: s.language(),
            label,
            forced: is_forced(s),
        })
        .collect();

    let duration_secs = seconds(output.format.duration.as_ref())
        .or_else(|| {
            output
                .streams
                .iter()
                .filter_map(|s| seconds(s.duration.as_ref()))
                .reduce(f64::max)
        })
        .filter(|d| *d > 0.0);

    let chapters = output
        .chapters
        .iter()
        .filter_map(|c| {
            Some(Chapter {
                title: tag(&c.tags, "title").filter(|t| !is_time(t)),
                start_secs: seconds(c.start_time.as_ref())?,
                end_secs: seconds(c.end_time.as_ref())?,
            })
        })
        .collect();

    Ok(Media {
        size_bytes: output.format.size.as_deref().and_then(|s| s.parse().ok()),
        container: container(&output.format.name, input),
        duration_secs,
        video,
        audio,
        subtitles,
        chapters,
    })
}

/// ffprobe has one name for Matroska and `WebM`; only the file name tells them apart.
fn container(format_name: &str, input: &PlaybackInput) -> Container {
    let names: Vec<&str> = format_name.split(',').collect();
    let path = match input {
        PlaybackInput::Remote { url, .. } => url.path().to_owned(),
        PlaybackInput::File(path) => path.to_string_lossy().into_owned(),
    };
    let has_webm_name = Path::new(&path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("webm"));
    if names.contains(&"mp4") {
        Container::Mp4
    } else if names.contains(&"webm") && has_webm_name {
        Container::Webm
    } else {
        Container::Other
    }
}

fn is_commentary(s: &Stream) -> bool {
    s.is("comment") || s.title_mentions("commentary")
}

fn is_forced(s: &Stream) -> bool {
    s.is("forced") || s.title_mentions("forced")
}

fn base_label(s: &Stream, position: usize) -> String {
    match s.language() {
        Some(code) => language::name(&code),
        None => s
            .title()
            .unwrap_or_else(|| format!("Track {}", position + 1)),
    }
}

fn audio_label(s: &Stream, position: usize) -> String {
    let layout = match s.channels {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        6 => "5.1".to_owned(),
        7 => "6.1".to_owned(),
        8 => "7.1".to_owned(),
        n => format!("{n} channels"),
    };
    let mut label = format!("{} {layout}", base_label(s, position));
    if is_commentary(s) {
        label.push_str(", commentary");
    }
    label
}

fn subtitle_stream_label(s: &Stream, position: usize) -> String {
    let mut label = base_label(s, position);
    if is_forced(s) {
        label.push_str(", forced");
    }
    if s.is("hearing_impaired") || s.title_mentions("sdh") {
        label.push_str(", SDH");
    }
    label
}

/// Tracks that would look the same get their title or a number.
pub fn unique(labels: &[(String, Option<String>)]) -> Vec<String> {
    let mut result: Vec<String> = Vec::with_capacity(labels.len());
    for (label, title) in labels {
        let ambiguous = labels.iter().filter(|(l, _)| l == label).count() > 1;
        let named = match title {
            Some(title) if ambiguous && !label.contains(title.as_str()) => {
                format!("{label} ({title})")
            }
            _ => label.clone(),
        };
        let mut candidate = named.clone();
        let mut number = 2;
        while result.contains(&candidate) {
            candidate = format!("{named} {number}");
            number += 1;
        }
        result.push(candidate);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> PlaybackInput {
        PlaybackInput::File(name.into())
    }

    #[test]
    fn reads_tracks_labels_and_chapters() {
        let json = br#"{
          "streams": [
            {"index":0,"codec_type":"video","codec_name":"mjpeg","width":600,"height":900,"disposition":{"attached_pic":1}},
            {"index":1,"codec_type":"video","codec_name":"hevc","width":3840,"height":1600,"pix_fmt":"yuv420p10le","color_transfer":"smpte2084"},
            {"index":2,"codec_type":"audio","codec_name":"truehd","channels":8,"disposition":{"default":1},"tags":{"language":"ger"}},
            {"index":3,"codec_type":"audio","codec_name":"ac3","channels":6,"tags":{"LANGUAGE":"eng"}},
            {"index":4,"codec_type":"audio","codec_name":"aac","channels":2,"tags":{"language":"eng","title":"Director Commentary"}},
            {"index":5,"codec_type":"subtitle","codec_name":"subrip","disposition":{"forced":1},"tags":{"language":"eng"}},
            {"index":6,"codec_type":"subtitle","codec_name":"hdmv_pgs_subtitle","tags":{"language":"eng"}},
            {"index":7,"codec_type":"subtitle","codec_name":"ass","tags":{"language":"jpn","title":"Signs"}},
            {"index":8,"codec_type":"subtitle","codec_name":"ass","tags":{"language":"jpn","title":"Full"}},
            {"index":9,"codec_type":"subtitle","codec_name":"subrip"}
          ],
          "chapters": [{"start_time":"0.0","end_time":"90.5","tags":{"title":"Intro"}},
                       {"start_time":"90.5","end_time":"99.0","tags":{"title":"00:01:30.500"}}],
          "format": {"format_name":"matroska,webm","duration":"5400.25"}
        }"#;
        let media = parse(json, &file("/m/a.mkv")).unwrap();
        assert_eq!(media.container, Container::Other);
        let video = media.video.as_ref().unwrap();
        assert_eq!((video.index, video.hdr), (1, Some("smpte2084")));
        let audio: Vec<_> = media.audio.iter().map(|a| a.track.label.as_str()).collect();
        assert_eq!(
            audio,
            ["German 7.1", "English 5.1", "English Stereo, commentary"]
        );
        let subs: Vec<_> = media.subtitles.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(
            subs,
            [
                "English, forced",
                "Japanese (Signs)",
                "Japanese (Full)",
                "Track 4"
            ]
        );
        assert_eq!(media.chapters[0].title.as_deref(), Some("Intro"));
        assert_eq!(media.chapters[1].title, None);
        assert_eq!(media.facts().audio_languages, ["de", "en"]);
        assert_eq!(media.facts().duration_secs, Some(5400.25));
    }

    #[test]
    fn webm_is_told_from_matroska_by_name() {
        assert_eq!(
            container("matroska,webm", &file("/a.webm")),
            Container::Webm
        );
        assert_eq!(
            container("matroska,webm", &file("/a.mkv")),
            Container::Other
        );
        assert_eq!(
            container("mov,mp4,m4a,3gp,3g2,mj2", &file("/a.m4v")),
            Container::Mp4
        );
        assert_eq!(container("mpegts", &file("/a.webm")), Container::Other);
    }

    #[test]
    fn equal_labels_are_numbered() {
        let same = [("English".to_owned(), None), ("English".to_owned(), None)];
        assert_eq!(unique(&same), ["English", "English 2"]);
    }
}
