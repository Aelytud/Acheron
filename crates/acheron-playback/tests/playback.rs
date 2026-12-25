//! Sessions from end to end with real ffmpeg processes.

#![allow(clippy::unwrap_used)] // Also in helpers outside of test functions.

mod common;

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use acheron_core::CoreError;
use acheron_core::playback::{
    Canvas, FrameShape, PlaybackInput, PlaybackMode, PlaybackRequest, Shot,
};
use acheron_core::ports::Player;
use acheron_core::stream::ExternalSubtitle;
use common::{SECRET, Upstream, ffprobe, frames, media, read, request, rig, succeeded};

fn local(path: &Path) -> PlaybackRequest {
    request(PlaybackInput::File(path.to_owned()))
}

async fn eventually(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what} did not happen");
}

#[tokio::test]
async fn direct_file_with_ranges() {
    let Some(media) = media() else { return };
    let rig = rig(|_| {});
    let info = rig.player.open(local(&media.mp4)).await.unwrap();
    assert_eq!(info.mode, PlaybackMode::Direct);
    assert_eq!(info.offset_secs, 0.0);
    let content = std::fs::read(&media.mp4).unwrap();
    let size = content.len();

    let whole = rig.player.file("u", info.id, None).await.unwrap();
    assert_eq!(whole.content_type, "video/mp4");
    assert!(whole.accept_ranges);
    assert_eq!(read(whole).await, (200, content.clone()));

    let part = rig.player.file("u", info.id, Some("bytes=100-299")).await;
    let part = part.unwrap();
    assert_eq!(
        part.content_range.as_deref(),
        Some(format!("bytes 100-299/{size}").as_str())
    );
    assert_eq!(read(part).await, (206, content[100..300].to_vec()));

    let suffix = rig.player.file("u", info.id, Some("bytes=-50")).await;
    assert_eq!(
        read(suffix.unwrap()).await,
        (206, content[size - 50..].to_vec())
    );

    let beyond = format!("bytes={size}-");
    let result = rig.player.file("u", info.id, Some(&beyond)).await.unwrap();
    assert_eq!(result.content_range, Some(format!("bytes */{size}")));
    assert_eq!(read(result).await, (416, vec![]));
    let hls = rig.player.hls("u", info.id, "index.m3u8").await;
    assert!(matches!(hls, Err(CoreError::NotFound(_))));

    let text = rig.player.subtitle("u", info.id, 0).await.unwrap();
    assert!(text.contains("00:00:12.000 --> 00:00:14.000"), "{text}");
    assert!(text.ends_with("NOTE complete\n"), "{text}");
}

#[tokio::test]
async fn direct_relay_hides_the_upstream() {
    let Some(media) = media() else { return };
    let content = std::fs::read(&media.mp4).unwrap();
    let upstream = Upstream::start(&[("a.mp4", content.clone())], None).await;
    let rig = rig(|_| {});
    let info = rig.player.open(request(upstream.input("a.mp4"))).await;
    let info = info.unwrap();
    assert_eq!(info.mode, PlaybackMode::Direct);

    let part = rig.player.file("u", info.id, Some("bytes=10-19")).await;
    let part = part.unwrap();
    assert_eq!(part.content_type, "video/mp4");
    assert_eq!(
        part.content_range,
        Some(format!("bytes 10-19/{}", content.len()))
    );
    assert_eq!(read(part).await, (206, content[10..20].to_vec()));
    let beyond = format!("bytes={}-", content.len());
    let result = rig.player.file("u", info.id, Some(&beyond)).await.unwrap();
    assert_eq!(
        result.content_range,
        Some(format!("bytes */{}", content.len()))
    );
    assert_eq!(read(result).await, (416, vec![]));
}

#[tokio::test]
async fn errors_never_contain_the_source() {
    let Some(media) = media() else { return };
    let content = std::fs::read(&media.mp4).unwrap();
    let upstream = Upstream::start(&[("a.mp4", content), ("b.mkv", vec![7; 5000])], None).await;
    let rig = rig(|_| {});
    let mut refused = request(upstream.input("a.mp4"));
    if let PlaybackInput::Remote { headers, .. } = &mut refused.input {
        headers.clear();
    }
    for request in [
        refused,
        request(upstream.input("missing.mkv")),
        request(upstream.input("b.mkv")),
    ] {
        let error = rig.player.open(request).await.unwrap_err();
        assert!(matches!(error, CoreError::Upstream(_)), "{error}");
        let text = format!("{error} {error:?}");
        assert!(!text.contains("127.0.0.1") && !text.contains(SECRET));
    }
    assert_eq!(rig.player.active_sessions(), 0);
    assert_eq!(rig.session_dirs(), 0);
}

/// Manifests that call themselves movies must not make ffmpeg contact other addresses.
#[tokio::test]
async fn manifests_are_not_followed() {
    if media().is_none() {
        return;
    }
    let internal = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("http://{}/a.mp4", internal.local_addr().unwrap());
    let hls = format!("#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\n{target}\n#EXT-X-ENDLIST\n");
    let dash = format!(
        r#"<?xml version="1.0"?><MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static"
        mediaPresentationDuration="PT10S" profiles="urn:mpeg:dash:profile:isoff-on-demand:2011">
        <Period><AdaptationSet mimeType="video/mp4"><Representation id="1" bandwidth="1000">
        <BaseURL>{target}</BaseURL></Representation></AdaptationSet></Period></MPD>"#
    );
    let concat = format!("ffconcat version 1.0\nfile '{target}'\n");
    let manifests = [("hls.mkv", hls), ("dash.mkv", dash), ("concat.mkv", concat)];
    let files = manifests.clone().map(|(n, text)| (n, text.into_bytes()));
    let upstream = Upstream::start(&files, None).await;
    let dir = tempfile::tempdir().unwrap();
    let rig = rig(|_| {});
    for (name, text) in &manifests {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        for input in [upstream.input(name), PlaybackInput::File(path)] {
            assert!(rig.player.probe(&input).await.is_err(), "{name}");
            assert!(rig.player.open(request(input)).await.is_err(), "{name}");
        }
    }
    let contact = tokio::time::timeout(Duration::from_millis(100), internal.accept()).await;
    assert!(contact.is_err(), "ffmpeg contacted the internal address");
}

#[tokio::test]
async fn remux_keeps_exact_times() {
    let Some(media) = media() else { return };
    let upstream = Upstream::start(&[("a.mkv", std::fs::read(&media.mkv).unwrap())], None).await;
    let rig = rig(|_| {});
    let source: HashMap<String, f64> = frames(&media.mkv).into_iter().collect();

    for (input, start) in [
        (upstream.input("a.mkv"), 13.3),
        (PlaybackInput::File(media.mkv.clone()), 0.0),
    ] {
        let mut request = request(input);
        request.start_secs = start;
        request.preferred_languages = vec!["de".into()];
        let info = rig.player.open(request).await.unwrap();
        assert_eq!(info.mode, PlaybackMode::Remux);
        assert!(info.offset_secs <= start && start - info.offset_secs < 7.0);

        let dir = rig.download(info.id).await;
        let index = dir.path().join("index.m3u8");
        let playlist = std::fs::read_to_string(&index).unwrap();
        let wanted: f64 = playlist
            .lines()
            .find_map(|l| {
                l.strip_prefix("#EXT-X-START:TIME-OFFSET=")?
                    .split(',')
                    .next()
            })
            .and_then(|offset| offset.parse().ok())
            .unwrap();
        assert!((info.offset_secs + wanted - start).abs() < 0.03, "{wanted}");

        // Every picture shows what the source shows at `offset + media time`. This demuxer may
        // report times one frame late for streams with B-frames.
        let shown = frames(&index);
        assert!(shown.len() > 300, "{}", shown.len());
        for (hash, time) in &shown {
            let error = time + info.offset_secs - source[hash];
            assert!(error.abs() < 0.1, "off by {error} at {time}");
        }

        // German 5.1 became AAC with all six channels and runs in step with the picture.
        let streams = ffprobe(&index, "stream=codec_name,channels");
        assert!(
            streams.contains("h264") && streams.contains("aac,6"),
            "{streams}"
        );
        let packets = ffprobe(&index, "packet=codec_type,pts_time");
        let first = |kind: &str| {
            let line = packets.lines().find(|l| l.starts_with(kind)).unwrap();
            line.split(',').nth(1).unwrap().parse::<f64>().unwrap()
        };
        assert!((first("video") - first("audio")).abs() < 0.15);
        rig.player.close("u", info.id).await.unwrap();
    }
}

#[tokio::test]
async fn subtitles_follow_the_media_element() {
    let Some(media) = media() else { return };
    let srt = b"1\n00:00:13,000 --> 00:00:15,000\nf\xfcr\n".to_vec();
    let upstream = Upstream::start(&[("s.srt", srt)], None).await;
    let rig = rig(|_| {});
    let mut request = local(&media.mkv);
    request.start_secs = 10.0;
    let external = |name: &str| ExternalSubtitle {
        url: upstream.link(name),
        language: "ger".into(),
        label: None,
    };
    request.external_subtitles = vec![external("s.srt"), external("missing.srt")];
    let info = rig.player.open(request).await.unwrap();
    let labels: Vec<_> = info.subtitles.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "English",
            "German, forced",
            "German, external",
            "German, external 2"
        ]
    );
    assert!(info.subtitles[1].forced);
    assert_eq!(info.chapters.len(), 2);
    assert_eq!(info.chapters[1].title.as_deref(), Some("Story"));

    rig.download(info.id).await;
    // ffmpeg versions treat the encoder delay of the sound (23 ms) differently.
    let has_cue = |text: &str, start: f64| {
        let wanted = start - info.offset_secs;
        text.lines()
            .filter_map(|l| {
                l.split_once(" --> ")?
                    .0
                    .strip_prefix("00:00:")?
                    .parse()
                    .ok()
            })
            .any(|shown: f64| (shown - wanted).abs() < 0.05)
    };
    for track in [0, 1] {
        let text = rig.player.subtitle("u", info.id, track).await.unwrap();
        assert!(has_cue(&text, 12.0) && has_cue(&text, 20.5), "{text}");
        assert!(!text.contains("two") && text.ends_with("NOTE complete\n"));
    }
    let text = rig.player.subtitle("u", info.id, 2).await.unwrap();
    assert!(has_cue(&text, 13.0) && text.contains("f\u{fc}r"));
    let missing = rig.player.subtitle("u", info.id, 3).await;
    assert!(matches!(missing, Err(CoreError::Upstream(_))));
    let unknown = rig.player.subtitle("u", info.id, 4).await;
    assert!(matches!(unknown, Err(CoreError::NotFound(_))));
}

/// Brightness of the first picture at `start`.
fn picture(input: &Path, start: f64) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-ss", &start.to_string()])
        .arg("-i")
        .arg(input)
        .args("-frames:v 1 -vf scale=320:180,format=gray -f rawvideo -".split(' '))
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout
}

fn difference(a: &[u8], b: &[u8]) -> u64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum()
}

#[tokio::test]
async fn transcode_starts_at_the_wanted_picture() {
    let Some(media) = media() else { return };
    let rig = rig(|c| c.max_transcodes = 1);
    let mut request = local(&media.mkv);
    request.start_secs = 13.4;
    request.capabilities.video_codecs = vec!["vp9".into()];
    let info = rig.player.open(request.clone()).await.unwrap();
    assert_eq!(info.mode, PlaybackMode::Transcode);
    assert!(
        (info.offset_secs - 13.4).abs() < 0.05,
        "{}",
        info.offset_secs
    );

    let second = rig.player.open(request).await.unwrap_err();
    assert!(matches!(second, CoreError::Unavailable(_)));

    let dir = rig.download(info.id).await;
    let index = dir.path().join("index.m3u8");
    let shown = picture(&index, 0.0);
    let best = (-5..=5)
        .min_by_key(|n| {
            let time = info.offset_secs + f64::from(*n) * 0.04 + 0.001;
            difference(&shown, &picture(&media.mkv, time))
        })
        .unwrap();
    assert!((-1..=1).contains(&best), "off by {best} frames");

    let playlist = std::fs::read_to_string(&index).unwrap();
    let lengths: Vec<f64> = playlist
        .lines()
        .filter_map(|l| {
            l.strip_prefix("#EXTINF:")?
                .trim_end_matches(',')
                .parse()
                .ok()
        })
        .collect();
    let (_, full) = lengths.split_last().unwrap();
    assert!(full.iter().all(|l| (l - 4.0).abs() < 0.1), "{lengths:?}");
}

#[tokio::test]
async fn hdr_depends_on_the_client() {
    let Some(media) = media() else { return };
    let rig = rig(|_| {});
    let mut request = local(&media.hevc);
    request.capabilities.video_codecs = vec!["h264".into(), "hevc".into()];
    request.capabilities.hdr = true;
    let info = rig.player.open(request.clone()).await.unwrap();
    assert_eq!((info.mode, info.hdr), (PlaybackMode::Remux, true));
    let dir = rig.download(info.id).await;
    let entries = "stream=codec_name,codec_tag_string,pix_fmt,color_transfer";
    let streams = ffprobe(&dir.path().join("index.m3u8"), entries);
    assert!(streams.contains("hevc,hvc1"), "{streams}");

    request.capabilities.hdr = false;
    request.max_height = Some(144);
    let info = rig.player.open(request).await.unwrap();
    assert_eq!((info.mode, info.hdr), (PlaybackMode::Transcode, false));
    let dir = rig.download(info.id).await;
    let index = dir.path().join("index.m3u8");
    let streams = ffprobe(&index, entries);
    assert!(streams.contains("h264") && streams.contains("yuv420p"));
    assert!(!streams.contains("smpte2084"), "{streams}");
    assert!(ffprobe(&index, "stream=width,height").contains("256,144"));
}

#[tokio::test]
async fn sessions_belong_to_their_owner() {
    let Some(media) = media() else { return };
    let rig = rig(|c| c.max_sessions = 1);
    let id = rig.player.open(local(&media.mkv)).await.unwrap().id;
    let p = &rig.player;
    let results = [
        p.info("other", id).await.map(drop),
        p.touch("other", id).await,
        p.close("other", id).await,
        p.file("other", id, None).await.map(drop),
        p.hls("other", id, "index.m3u8").await.map(drop),
        p.subtitle("other", id, 0).await.map(drop),
    ];
    for result in results {
        assert!(matches!(result, Err(CoreError::NotFound(_))));
    }
    for name in ["../a", "..", "sub-3.vtt", "/etc/passwd", "99999.m4s", ""] {
        let result = p.hls("u", id, name).await;
        assert!(matches!(result, Err(CoreError::NotFound(_))), "{name}");
    }

    let full = p.open(local(&media.mkv)).await.unwrap_err();
    assert!(matches!(full, CoreError::Unavailable(_)));
    assert_eq!((p.active_sessions(), rig.session_dirs()), (1, 1));
    p.close("u", id).await.unwrap();
    assert_eq!((p.active_sessions(), rig.session_dirs()), (0, 0));
    assert!(p.open(local(&media.mkv)).await.is_ok(), "the slot is free");
}

/// ffmpeg processes that work in `dir`.
fn processes(dir: &Path) -> usize {
    let list = succeeded(&Command::new("ps").args(["-eo", "args"]).output().unwrap());
    let dir = dir.to_str().unwrap();
    list.lines().filter(|l| l.contains(dir)).count()
}

/// 10 minutes of tiny pictures: enough for ffmpeg to be stopped by the read-ahead limit.
fn long_file(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("long.mkv");
    let output = Command::new("ffmpeg")
        .args("-nostdin -loglevel error -f lavfi -i testsrc2=s=160x90:r=5:d=600".split(' '))
        .args("-f lavfi -i sine=440:d=600 -i".split(' '))
        .arg(&media().unwrap().mkv)
        .args("-map 0 -map 1 -map 2:s:0 -c:v libx264 -preset ultrafast -g 20 -c:s srt".split(' '))
        .arg(&path)
        .output()
        .unwrap();
    succeeded(&output);
    path
}

#[tokio::test]
async fn ffmpeg_waits_for_the_player_and_ends_with_the_session() {
    if media().is_none() {
        return;
    }
    let files = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let long = long_file(files.path());
    let mut rig = rig(|c| c.idle_timeout_secs = 1);
    let produced = |dir: &Path| {
        let session = std::fs::read_dir(dir).unwrap().next().unwrap().unwrap();
        std::fs::read_dir(session.path())
            .unwrap()
            .filter(|e| {
                let path = e.as_ref().unwrap().path();
                path.extension().is_some_and(|e| e == "m4s")
            })
            .count()
    };

    let id = rig.player.open(local(&long)).await.unwrap().id;
    // 60 s of 4 s segments, not 600 s. Then nothing happens until the player goes on.
    let mut paused = 0;
    for _ in 0..100 {
        rig.player.touch("u", id).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let now = produced(rig.cache.path());
        if now >= 15 && now == paused {
            break;
        }
        paused = now;
    }
    assert!((15..=17).contains(&paused), "{paused}");
    assert_eq!(processes(rig.cache.path()), 1);
    rig.player.hls("u", id, "00010.m4s").await.unwrap();
    eventually("more segments", || produced(rig.cache.path()) > paused + 5).await;

    eventually("the idle timeout", || rig.player.active_sessions() == 0).await;
    eventually("the cleanup", || rig.session_dirs() == 0).await;
    assert_eq!(processes(rig.cache.path()), 0);

    rig.player.open(local(&long)).await.unwrap();
    assert_eq!(processes(rig.cache.path()), 1);
    rig.shutdown.take().unwrap().send(()).unwrap();
    eventually("the shutdown", || rig.session_dirs() == 0).await;
    assert_eq!(processes(rig.cache.path()), 0);
    let late = rig.player.open(local(&long)).await;
    assert!(matches!(late, Err(CoreError::Unavailable(_))));
}

#[tokio::test]
async fn cues_are_there_with_their_segment() {
    if media().is_none() {
        return;
    }
    let files = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let long = long_file(files.path());
    let rig = rig(|_| {});
    let id = rig.player.open(local(&long)).await.unwrap().id;
    // Segments of 4 s; the last cue has no successor in the file.
    let cues = [(1, "\n00:00:02."), (4, "\n00:00:12."), (6, "\n00:00:20.5")];
    for number in 1..=6 {
        let segment = format!("{number:05}.m4s");
        rig.player.hls("u", id, &segment).await.unwrap();
        let text = rig.player.subtitle("u", id, 0).await.unwrap();
        for (_, cue) in cues.iter().filter(|(from, _)| *from <= number) {
            assert!(text.contains(cue), "{cue} is missing in {text}");
        }
        assert!(!text.contains("NOTE complete"), "still running");
    }
}

#[tokio::test]
async fn a_cancelled_request_leaves_nothing_behind() {
    let Some(media) = media() else { return };
    let rig = rig(|c| c.max_sessions = 1);
    for millis in [30, 60, 90, 120] {
        let open = rig.player.open(local(&media.hevc));
        let _ = tokio::time::timeout(Duration::from_millis(millis), open).await;
    }
    eventually("the cleanup", || {
        rig.session_dirs() == rig.player.active_sessions()
            && processes(rig.cache.path()) <= rig.player.active_sessions()
    })
    .await;
}

#[tokio::test]
async fn a_broken_source_is_reported() {
    let Some(media) = media() else { return };
    let content = std::fs::read(&media.mkv).unwrap();
    let half = content.len() / 2;
    let upstream = Upstream::start(&[("a.mkv", content)], Some(half)).await;
    let rig = rig(|_| {});
    let id = rig
        .player
        .open(request(upstream.input("a.mkv")))
        .await
        .unwrap()
        .id;
    let mut result = rig.player.hls("u", id, "index.m3u8").await;
    // ffmpeg tries to reconnect for about 12 s.
    for _ in 0..300 {
        if result.is_err() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        result = rig.player.hls("u", id, "index.m3u8").await;
    }
    let error = result.err().unwrap();
    assert_eq!(error.to_string(), "The source stopped responding.");
    assert!(rig.player.hls("u", id, "00001.m4s").await.is_ok());
}

#[tokio::test]
async fn start_removes_only_old_sessions() {
    let cache = tempfile::tempdir().unwrap();
    let old = format!("session-{}", uuid::Uuid::new_v4());
    for name in [old.as_str(), "session-mine", "photos"] {
        std::fs::create_dir(cache.path().join(name)).unwrap();
        std::fs::write(cache.path().join(name).join("x"), "x").unwrap();
    }
    let link = format!("session-{}", uuid::Uuid::new_v4());
    std::os::unix::fs::symlink(cache.path().join("photos"), cache.path().join(&link)).unwrap();
    let _rig = rig(|c| c.cache_dir = cache.path().to_owned());
    assert!(!cache.path().join(old).exists());
    assert!(cache.path().join(link).exists());
    assert!(cache.path().join("session-mine/x").exists());
    assert!(cache.path().join("photos/x").exists());
}

#[tokio::test]
async fn facts_for_the_library() {
    let Some(media) = media() else { return };
    let rig = rig(|_| {});
    let input = PlaybackInput::File(media.mkv.clone());
    let facts = rig.player.probe(&input).await.unwrap();
    assert_eq!(facts.video_codec.as_deref(), Some("h264"));
    assert_eq!((facts.width, facts.height), (Some(320), Some(180)));
    assert_eq!(facts.audio_languages, ["de", "en"]);
    assert!((facts.duration_secs.unwrap() - 30.0).abs() < 0.2);
    let missing = PlaybackInput::File("/nowhere/a.mkv".into());
    assert!(rig.player.probe(&missing).await.is_err());
}

#[tokio::test]
async fn a_picture_out_of_the_video() {
    let Some(media) = media() else { return };
    let rig = rig(|_| {});
    let input = PlaybackInput::File(media.mp4.clone());
    let canvas = rig.player.canvas(&input).await.unwrap();
    let shot = |at_secs| Shot {
        at_secs,
        keyframe: false,
        focus: None,
    };
    for (shape, size) in [
        (FrameShape::Poster, "600,900"),
        (FrameShape::Background, "320,180"),
        (FrameShape::Scene, "640,360"),
    ] {
        // Far behind the end is the last picture.
        for at in [1.0, 9999.0] {
            let frame = rig.player.frame(&input, &canvas, shot(at), shape).await;
            let bytes = frame.unwrap().bytes;
            assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("a.jpg");
            std::fs::write(&file, bytes).unwrap();
            assert_eq!(ffprobe(&file, "stream=width,height").trim(), size);
        }
    }
    let missing = PlaybackInput::File("/nowhere.mkv".into());
    let poster = FrameShape::Poster;
    let failed = rig.player.frame(&missing, &canvas, shot(1.0), poster).await;
    assert!(failed.is_err());
    assert!(rig.player.look(&missing).await.is_err());
}

#[tokio::test]
async fn bars_of_a_video_are_cut_off() {
    if media().is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pillars.mp4");
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=480x360:rate=10:duration=24",
        ])
        .args([
            "-vf",
            "pad=640:360:80:0",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
        ])
        .args(["-g", "10", "-pix_fmt", "yuv420p"])
        .arg(&file)
        .status()
        .unwrap();
    assert!(made.success());
    let rig = rig(|_| {});
    let input = PlaybackInput::File(file);
    let look = rig.player.look(&input).await.unwrap();
    assert!((look.canvas.left - 0.125).abs() < 0.01, "{:?}", look.canvas);
    assert!((look.canvas.right - 0.125).abs() < 0.01);
    assert_eq!((look.canvas.top, look.canvas.bottom), (0.0, 0.0));
    let canvas = rig.player.canvas(&input).await.unwrap();
    assert_eq!(canvas, Canvas { ..look.canvas });
    let shape = FrameShape::Background;
    let frame = rig
        .player
        .frame(&input, &canvas, look.background, shape)
        .await;
    let picture = dir.path().join("a.jpg");
    std::fs::write(&picture, frame.unwrap().bytes).unwrap();
    let size = ffprobe(&picture, "stream=width,height");
    let width: u32 = size.split(',').next().unwrap().parse().unwrap();
    assert!((470..=480).contains(&width), "{size}");
}
