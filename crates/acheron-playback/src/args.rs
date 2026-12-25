//! Command lines. Everything is a separate argument, no shell is involved.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use acheron_core::playback::PlaybackInput;
use acheron_core::{CoreError, CoreResult};

use crate::decision::{AudioAction, Plan, VideoAction};

/// Target length of a segment.
pub const SEGMENT_SECS: u32 = 4;

/// A stalled connection is given up after this time without a byte (microseconds).
const IO_TIMEOUT_MICROS: &str = "15000000";

/// Real containers only. Manifests (HLS, DASH, concat) name further addresses, so a prepared
/// "movie" could make ffmpeg send requests into the internal network.
const MEDIA_FORMATS: &str =
    "matroska,webm,mov,mp4,m4a,3gp,3g2,mj2,avi,mpegts,mpeg,flv,asf,ogg,rm,nut,mxf,wtv";
const SUBTITLE_FORMATS: &str = "srt,ass,webvtt";

/// The input with its safety options. The protocol whitelist separates remote and local sources a
/// second time.
pub fn input(input: &PlaybackInput) -> CoreResult<Vec<OsString>> {
    let mut args: Vec<OsString> = Vec::new();
    push(&mut args, &["-format_whitelist", MEDIA_FORMATS]);
    match input {
        PlaybackInput::Remote { url, headers } => {
            if !matches!(url.scheme(), "http" | "https") {
                return Err(CoreError::Invalid(
                    "Only http and https sources can be played.".into(),
                ));
            }
            push(
                &mut args,
                &[
                    "-protocol_whitelist",
                    "http,https,tcp,tls,crypto",
                    "-rw_timeout",
                    IO_TIMEOUT_MICROS,
                ],
            );
            let mut other = String::new();
            for (name, value) in headers.iter().filter(|(n, v)| is_header(n, v)) {
                if name.eq_ignore_ascii_case("user-agent") {
                    push(&mut args, &["-user_agent", value]);
                } else if !name.eq_ignore_ascii_case("range") {
                    other.push_str(name);
                    other.push_str(": ");
                    other.push_str(value);
                    other.push_str("\r\n");
                }
            }
            if !other.is_empty() {
                push(&mut args, &["-headers", &other]);
            }
            push(&mut args, &["-i", url.as_str()]);
        }
        PlaybackInput::File(path) => {
            push(&mut args, &["-protocol_whitelist", "file", "-i"]);
            // The prefix keeps names such as `concat:x` or `-y` from being interpreted.
            let mut name = OsString::from("file:");
            name.push(path);
            args.push(name);
        }
    }
    Ok(args)
}

/// Line breaks in a value would add headers of their own.
fn is_header(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && !value.contains(['\r', '\n', '\0'])
}

fn reconnect(source: &PlaybackInput) -> &'static [&'static str] {
    match source {
        PlaybackInput::Remote { .. } => &[
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_on_network_error",
            "1",
            // The attempts are nested in ffmpeg: this ends after about 10 s, 5 would take 50 s.
            "-reconnect_delay_max",
            "2",
        ],
        PlaybackInput::File(_) => &[],
    }
}

fn push(args: &mut Vec<OsString>, values: &[&str]) {
    args.extend(values.iter().map(OsString::from));
}

fn global() -> Vec<OsString> {
    let mut args = Vec::new();
    push(
        &mut args,
        &[
            "-hide_banner",
            "-nostdin",
            "-nostats",
            "-loglevel",
            "warning",
            "-y",
        ],
    );
    args
}

/// A text subtitle track of the source and the WebVTT file it is written to.
pub type SubtitleOutput = (u32, PathBuf);

pub struct HlsJob<'a> {
    pub input: &'a PlaybackInput,
    pub plan: &'a Plan,
    pub start_secs: f64,
    pub preset: &'a str,
    /// The installed ffmpeg has `zscale` and `tonemap`.
    pub can_tonemap: bool,
    pub subtitles: &'a [SubtitleOutput],
}

/// One process writes fragmented MP4 to its standard output and the text subtitles into files.
///
/// `-copyts -start_at_zero` together with `frag_discont` keeps the times of the title in the
/// fragments. A copied picture starts at the keyframe before the wanted position, and these times
/// tell exactly where that is.
pub fn hls(job: &HlsJob<'_>) -> CoreResult<Vec<OsString>> {
    let mut args = global();
    push(&mut args, reconnect(job.input));
    push(&mut args, &["-fflags", "+genpts"]);
    let copy = matches!(job.plan.video, VideoAction::Copy { .. });
    if copy {
        // Otherwise converted audio would start at the wanted position and the copied picture
        // seconds earlier.
        push(&mut args, &["-noaccurate_seek"]);
    }
    if job.start_secs > 0.0 {
        push(&mut args, &["-ss", &format!("{:.3}", job.start_secs)]);
    }
    args.extend(input(job.input)?);
    push(
        &mut args,
        &[
            "-copyts",
            "-start_at_zero",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-map",
            &format!("0:{}", job.plan.video_index),
        ],
    );
    if let Some((index, _)) = job.plan.audio {
        push(&mut args, &["-map", &format!("0:{index}")]);
    }
    match job.plan.video {
        VideoAction::Copy { hevc } => {
            push(&mut args, &["-c:v", "copy"]);
            if hevc {
                push(&mut args, &["-tag:v", "hvc1"]);
            }
        }
        VideoAction::H264 {
            width,
            height,
            hdr,
            deinterlace,
        } => {
            let filter = filters(width, height, hdr, job.can_tonemap, deinterlace);
            let rate = max_rate_kbit(height);
            push(
                &mut args,
                &[
                    "-c:v",
                    "libx264",
                    "-preset",
                    job.preset,
                    "-crf",
                    "21",
                    "-maxrate",
                    &format!("{rate}k"),
                    "-bufsize",
                    &format!("{}k", rate * 2),
                    "-vf",
                    &filter,
                    // Relative to the previous keyframe because the times do not start at 0.
                    "-force_key_frames",
                    &format!("expr:if(isnan(prev_forced_t),1,gte(t,prev_forced_t+{SEGMENT_SECS}))"),
                ],
            );
        }
    }
    match job.plan.audio {
        Some((_, AudioAction::Copy)) => push(&mut args, &["-c:a", "copy"]),
        Some((_, AudioAction::Aac { channels })) => {
            let rate = if channels > 2 { "384k" } else { "192k" };
            push(
                &mut args,
                &["-c:a", "aac", "-ac", &channels.to_string(), "-b:a", rate],
            );
        }
        None => {}
    }
    push(
        &mut args,
        &[
            "-max_muxing_queue_size",
            "4096",
            // Fragments inside a long group of pictures keep the memory of ffmpeg small.
            "-frag_duration",
            &(SEGMENT_SECS * 1_000_000).to_string(),
            // delay_moov: the header of AC-3 and E-AC-3 needs the first packets.
            "-movflags",
            "+frag_keyframe+delay_moov+default_base_moof+negative_cts_offsets+frag_discont",
            "-use_editlist",
            "0",
            "-f",
            "mp4",
            "pipe:1",
        ],
    );
    subtitle_outputs(&mut args, job.subtitles);
    Ok(args)
}

/// Reads all text subtitles of a file that is played directly.
pub fn extract_subtitles(
    source: &PlaybackInput,
    outputs: &[SubtitleOutput],
) -> CoreResult<Vec<OsString>> {
    let mut args = global();
    push(&mut args, reconnect(source));
    args.extend(input(source)?);
    push(&mut args, &["-copyts", "-start_at_zero"]);
    subtitle_outputs(&mut args, outputs);
    Ok(args)
}

fn subtitle_outputs(args: &mut Vec<OsString>, outputs: &[SubtitleOutput]) {
    for (index, path) in outputs {
        push(
            args,
            &[
                "-map",
                &format!("0:{index}"),
                "-c:s",
                "webvtt",
                "-flush_packets",
                "1",
                // Real tracks have less than 1 MB; protects the disk from broken ones.
                "-fs",
                "8388608",
                "-f",
                "webvtt",
            ],
        );
        args.push(file_url(path));
    }
}

fn file_url(path: &Path) -> OsString {
    let mut url = OsString::from("file:");
    url.push(path);
    url
}

/// Converts a subtitle file from standard input. `format` is an ffmpeg demuxer.
pub fn convert_subtitle(format: &str) -> Vec<OsString> {
    let mut args = global();
    // The global options contain -nostdin, which only concerns key presses.
    push(
        &mut args,
        &[
            "-protocol_whitelist",
            "pipe",
            "-format_whitelist",
            SUBTITLE_FORMATS,
            "-f",
            format,
            "-i",
            "pipe:0",
            "-c:s",
            "webvtt",
            "-f",
            "webvtt",
            "pipe:1",
        ],
    );
    args
}

fn filters(
    width: u32,
    height: u32,
    hdr: Option<&str>,
    can_tonemap: bool,
    deinterlace: bool,
) -> String {
    let mut chain = Vec::new();
    if deinterlace {
        chain.push("yadif=deint=interlaced".to_owned());
    }
    // Shrinking first makes the expensive tone mapping cheaper.
    chain.push(format!(
        "scale=w='min(iw,{width})':h='min(ih,{height})':force_original_aspect_ratio=decrease:force_divisible_by=2"
    ));
    chain.extend(hdr.map(|transfer| to_sdr(transfer, can_tonemap)));
    chain.push("format=yuv420p".to_owned());
    chain.join(",")
}

/// Filter that turns HDR colours into usual ones.
pub fn to_sdr(transfer: &str, can_tonemap: bool) -> String {
    if can_tonemap {
        // Files often lack the other colour tags, and without them zscale refuses to work.
        format!(
            "zscale=tin={transfer}:pin=bt2020:min=bt2020nc:t=linear:npl=100,format=gbrpf32le,\
             zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv"
        )
    } else {
        // The colours look pale, but at least nobody takes the result for HDR.
        "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709".to_owned()
    }
}

fn max_rate_kbit(height: u32) -> u32 {
    match height {
        0..=480 => 2_500,
        481..=720 => 5_000,
        721..=1080 => 10_000,
        _ => 25_000,
    }
}

#[cfg(test)]
mod tests {
    use acheron_core::playback::PlaybackMode;

    use super::*;

    fn text(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn after(args: &[String], name: &str) -> String {
        args[args.iter().position(|a| a == name).unwrap() + 1].clone()
    }

    fn plan(video: VideoAction, audio: AudioAction) -> Plan {
        Plan {
            mode: PlaybackMode::Remux,
            video_index: 0,
            video,
            audio: Some((2, audio)),
        }
    }

    #[test]
    fn remote_headers_cannot_be_injected() {
        let remote = PlaybackInput::Remote {
            url: "https://h/a.mkv?x=1".parse().unwrap(),
            headers: vec![
                ("User-Agent".into(), "Player".into()),
                ("Referer".into(), "https://h/".into()),
                ("X-Bad".into(), "a\r\nHost: evil".into()),
                ("Bad\r\nName".into(), "a".into()),
            ],
        };
        let args = text(&input(&remote).unwrap());
        assert_eq!(after(&args, "-user_agent"), "Player");
        assert_eq!(after(&args, "-headers"), "Referer: https://h/\r\n");
        assert_eq!(
            after(&args, "-protocol_whitelist"),
            "http,https,tcp,tls,crypto"
        );
    }

    #[test]
    fn other_schemes_are_refused() {
        let remote = PlaybackInput::Remote {
            url: "file:///etc/passwd".parse().unwrap(),
            headers: vec![],
        };
        assert!(matches!(input(&remote), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn local_files_are_only_files() {
        let args = text(&input(&PlaybackInput::File("/m/-y concat:a.mkv".into())).unwrap());
        assert_eq!(after(&args, "-protocol_whitelist"), "file");
        assert_eq!(after(&args, "-i"), "file:/m/-y concat:a.mkv");
    }

    #[test]
    fn copy_and_convert() {
        let source = PlaybackInput::File("/a.mkv".into());
        let copy = plan(VideoAction::Copy { hevc: true }, AudioAction::Copy);
        let mut job = HlsJob {
            input: &source,
            plan: &copy,
            start_secs: 61.5,
            preset: "veryfast",
            can_tonemap: true,
            subtitles: &[(3, "/c/sub-3.vtt".into())],
        };
        let args = text(&hls(&job).unwrap());
        assert!(args.contains(&"-noaccurate_seek".to_owned()));
        assert_eq!(after(&args, "-ss"), "61.500");
        assert_eq!(after(&args, "-tag:v"), "hvc1");
        assert_eq!(args.last().unwrap(), "file:/c/sub-3.vtt");
        assert!(!args.contains(&"-reconnect".to_owned()));

        let convert = plan(
            VideoAction::H264 {
                width: 1280,
                height: 720,
                hdr: Some("smpte2084"),
                deinterlace: false,
            },
            AudioAction::Aac { channels: 6 },
        );
        job.plan = &convert;
        let args = text(&hls(&job).unwrap());
        assert!(!args.contains(&"-noaccurate_seek".to_owned()));
        assert!(after(&args, "-vf").contains("tonemap=hable"));
        assert_eq!(after(&args, "-maxrate"), "5000k");
        assert_eq!(after(&args, "-ac"), "6");
        job.can_tonemap = false;
        assert!(!after(&text(&hls(&job).unwrap()), "-vf").contains("tonemap="));
    }
}
