//! Direct, remux or transcode? Pure functions.

use acheron_core::playback::{PlaybackMode, PlaybackRequest};
use acheron_core::{CoreError, CoreResult};

use crate::probe::{AudioStream, Container, Media, VideoStream};
use acheron_core::language;

/// Codecs the MP4 muxer can put into fragments that browsers accept.
const FMP4_AUDIO: &[&str] = &["aac", "ac3", "eac3", "flac", "opus", "mp3"];
const FMP4_VIDEO: &[&str] = &["h264", "hevc", "av1", "vp9"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioAction {
    Copy,
    Aac { channels: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoAction {
    Copy {
        hevc: bool,
    },
    H264 {
        /// The picture is shrunk to fit into this box.
        width: u32,
        height: u32,
        /// Transfer function of the HDR picture that becomes SDR.
        hdr: Option<&'static str>,
        deinterlace: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub mode: PlaybackMode,
    pub video_index: u32,
    pub video: VideoAction,
    /// Stream index and what happens to it; `None` for silent files.
    pub audio: Option<(u32, AudioAction)>,
}

pub fn decide(
    media: &Media,
    request: &PlaybackRequest,
    transcode_max_height: u32,
) -> CoreResult<Plan> {
    let video = media
        .video
        .as_ref()
        .ok_or_else(|| CoreError::Upstream("The source contains no video.".into()))?;
    let client = &request.capabilities;
    let limit = [request.max_height, client.max_height]
        .into_iter()
        .flatten()
        .filter(|h| *h > 0)
        .min();
    let audio = choose_audio(media, request);
    let audio_supported = audio.is_none_or(|a| contains(&client.audio_codecs, &a.track.codec));

    let video_ok = contains(&client.video_codecs, &video.codec)
        && decodable_format(video)
        && (video.hdr.is_none() || client.hdr)
        && limit.is_none_or(|limit| fits(video, limit));

    // Safari only plays HEVC with this tag; a remux writes it.
    let tag_ok = video.codec != "hevc" || video.codec_tag == "hvc1";
    let direct = video_ok
        && tag_ok
        && media.container != Container::Other
        && audio_supported
        && audio.is_none_or(|a| plays_by_default(media, a));

    let video_action = if video_ok && FMP4_VIDEO.contains(&video.codec.as_str()) {
        VideoAction::Copy {
            hevc: video.codec == "hevc",
        }
    } else {
        let height = limit
            .unwrap_or(transcode_max_height)
            .min(transcode_max_height)
            .max(2);
        VideoAction::H264 {
            width: box_width(height),
            height,
            hdr: video.hdr,
            deinterlace: video.interlaced,
        }
    };
    let mode = match (direct, video_action) {
        (true, _) => PlaybackMode::Direct,
        (false, VideoAction::Copy { .. }) => PlaybackMode::Remux,
        (false, VideoAction::H264 { .. }) => PlaybackMode::Transcode,
    };
    let audio = audio.map(|a| {
        let action = if audio_supported && FMP4_AUDIO.contains(&a.track.codec.as_str()) {
            AudioAction::Copy
        } else {
            AudioAction::Aac {
                channels: a.track.channels.clamp(1, 6),
            }
        };
        (a.track.index, action)
    });
    Ok(Plan {
        mode,
        video_index: video.index,
        video: video_action,
        audio,
    })
}

fn contains(list: &[String], codec: &str) -> bool {
    list.iter().any(|c| c.eq_ignore_ascii_case(codec))
}

/// Browsers decode 4:2:0 only, and H.264 only with 8 bits (10 bit H.264 is common for anime).
fn decodable_format(video: &VideoStream) -> bool {
    match video.pixel_format.as_str() {
        "yuv420p" | "yuvj420p" => true,
        "yuv420p10le" => video.codec != "h264",
        _ => false,
    }
}

/// Width of a 16:9 picture. Wide films are cut in height, so a 1920x800 file counts as 1080p.
fn box_width(height: u32) -> u32 {
    (height * 16).div_ceil(9).next_multiple_of(2)
}

fn fits(video: &VideoStream, limit: u32) -> bool {
    // A little tolerance for 17:9 cinema formats.
    video.height <= limit && video.width <= box_width(limit) * 11 / 10
}

/// Browsers offer no choice of the audio track in a file, they play the first one.
fn plays_by_default(media: &Media, chosen: &AudioStream) -> bool {
    let first = media.audio.first().map(|a| a.track.index);
    let other_default = media.audio.iter().any(|a| a.track.default);
    first == Some(chosen.track.index) && (chosen.track.default || !other_default)
}

/// Whether the audio may be in this language; tracks without a language get the benefit of the doubt.
pub fn may_speak(media: &Media, code: &str) -> bool {
    let code = language::normalize(code);
    media
        .audio
        .iter()
        .filter(|a| !a.commentary)
        .any(|a| a.track.language.is_none() || a.track.language == code)
}

/// The wanted track, else the best one in a preferred language, else the best one at all. A track
/// number can come from another source of the same title, so an unknown one is no error.
fn choose_audio<'a>(media: &'a Media, request: &PlaybackRequest) -> Option<&'a AudioStream> {
    let wanted = request
        .audio_index
        .and_then(|index| media.audio.iter().find(|a| a.track.index == index));
    if wanted.is_some() {
        return wanted;
    }
    let best = |candidates: Vec<&'a AudioStream>| {
        candidates
            .iter()
            .find(|a| a.track.default && !a.commentary)
            .or_else(|| candidates.iter().find(|a| !a.commentary))
            .or_else(|| candidates.first())
            .copied()
    };
    let preferred = request
        .preferred_languages
        .iter()
        .filter_map(|code| language::normalize(code))
        .find_map(|code| {
            best(
                media
                    .audio
                    .iter()
                    .filter(|a| !a.commentary && a.track.language.as_ref() == Some(&code))
                    .collect(),
            )
        });
    preferred.or_else(|| best(media.audio.iter().collect()))
}

#[cfg(test)]
mod tests {
    use acheron_core::playback::{AudioTrack, ClientCapabilities, PlaybackInput};

    use super::*;

    fn audio(index: u32, language: &str, codec: &str, channels: u32, default: bool) -> AudioStream {
        AudioStream {
            track: AudioTrack {
                index,
                language: Some(language.into()),
                label: String::new(),
                codec: codec.into(),
                channels,
                default,
            },
            commentary: false,
        }
    }

    fn media() -> Media {
        Media {
            size_bytes: None,
            container: Container::Mp4,
            duration_secs: Some(100.0),
            video: Some(VideoStream {
                index: 0,
                codec: "h264".into(),
                codec_tag: "avc1".into(),
                pixel_format: "yuv420p".into(),
                width: 1920,
                height: 800,
                hdr: None,
                interlaced: false,
            }),
            audio: vec![
                audio(1, "en", "aac", 2, true),
                audio(2, "de", "dts", 8, false),
            ],
            subtitles: vec![],
            chapters: vec![],
        }
    }

    fn request() -> PlaybackRequest {
        PlaybackRequest {
            owner: "u".into(),
            input: PlaybackInput::File("/a.mp4".into()),
            announced_bytes: None,
            external_subtitles: vec![],
            capabilities: ClientCapabilities {
                video_codecs: vec!["h264".into(), "hevc".into()],
                audio_codecs: vec!["aac".into(), "eac3".into()],
                hdr: false,
                max_height: None,
            },
            start_secs: 0.0,
            audio_index: None,
            required_language: None,
            preferred_languages: vec![],
            max_height: None,
        }
    }

    fn mode(media: &Media, request: &PlaybackRequest) -> PlaybackMode {
        decide(media, request, 1080).unwrap().mode
    }

    #[test]
    fn a_claimed_language_is_checked() {
        let mut media = media();
        assert!(may_speak(&media, "ger"));
        assert!(!may_speak(&media, "fr"));
        media.audio[1].commentary = true;
        assert!(!may_speak(&media, "de"));
        media.audio[0].track.language = None;
        assert!(may_speak(&media, "fr"));
    }

    #[test]
    fn friendly_files_are_direct() {
        assert_eq!(mode(&media(), &request()), PlaybackMode::Direct);
        let mut mkv = media();
        mkv.container = Container::Other;
        let plan = decide(&mkv, &request(), 1080).unwrap();
        assert_eq!(plan.mode, PlaybackMode::Remux);
        assert_eq!(plan.audio, Some((1, AudioAction::Copy)));
    }

    #[test]
    fn another_audio_track_needs_a_remux() {
        let mut german = request();
        german.preferred_languages = vec!["fra".into(), "ger".into()];
        let plan = decide(&media(), &german, 1080).unwrap();
        assert_eq!(plan.mode, PlaybackMode::Remux);
        assert_eq!(plan.audio, Some((2, AudioAction::Aac { channels: 6 })));

        german.audio_index = Some(1);
        assert_eq!(mode(&media(), &german), PlaybackMode::Direct);
        german.audio_index = Some(9);
        let plan = decide(&media(), &german, 1080).unwrap();
        assert_eq!(plan.audio.unwrap().0, 2);
    }

    #[test]
    fn commentary_is_never_chosen_by_itself() {
        let mut m = media();
        m.audio[0].commentary = true;
        let plan = decide(&m, &request(), 1080).unwrap();
        assert_eq!(plan.audio.unwrap().0, 2);
    }

    #[test]
    fn unsupported_pictures_are_converted() {
        let change = |f: &dyn Fn(&mut VideoStream)| {
            let mut m = media();
            f(m.video.as_mut().unwrap());
            mode(&m, &request())
        };
        assert_eq!(change(&|v| v.codec = "av1".into()), PlaybackMode::Transcode);
        assert_eq!(
            change(&|v| v.pixel_format = "yuv420p10le".into()),
            PlaybackMode::Transcode
        );
        assert_eq!(
            change(&|v| v.hdr = Some("smpte2084")),
            PlaybackMode::Transcode
        );
        // hev1 in MP4: the codec is fine, the tag is not.
        assert_eq!(
            change(&|v| {
                v.codec = "hevc".into();
                v.codec_tag = "hev1".into();
            }),
            PlaybackMode::Remux
        );
    }

    #[test]
    fn hdr_is_copied_for_hdr_clients() {
        let mut m = media();
        let video = m.video.as_mut().unwrap();
        video.codec = "hevc".into();
        video.codec_tag = "hvc1".into();
        video.pixel_format = "yuv420p10le".into();
        video.hdr = Some("smpte2084");
        let mut r = request();
        r.capabilities.hdr = true;
        assert_eq!(mode(&m, &r), PlaybackMode::Direct);
        r.capabilities.hdr = false;
        let plan = decide(&m, &r, 1080).unwrap();
        assert!(matches!(plan.video, VideoAction::H264 { hdr: Some(_), .. }));
    }

    #[test]
    fn height_limits_look_at_the_class_of_the_picture() {
        let mut r = request();
        r.max_height = Some(1080);
        assert_eq!(mode(&media(), &r), PlaybackMode::Direct);
        // 1920x800 is a 1080p film although it has fewer than 900 lines.
        r.max_height = Some(900);
        assert_eq!(mode(&media(), &r), PlaybackMode::Transcode);
        r.max_height = Some(720);
        r.capabilities.max_height = Some(480);
        let plan = decide(&media(), &r, 1080).unwrap();
        assert!(matches!(
            plan.video,
            VideoAction::H264 {
                width: 854,
                height: 480,
                ..
            }
        ));
    }

    #[test]
    fn a_file_without_video_is_refused() {
        let mut m = media();
        m.video = None;
        assert!(decide(&m, &request(), 1080).is_err());
    }
}
