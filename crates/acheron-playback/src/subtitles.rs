//! Subtitles as WebVTT, relative to second 0 of the media element.

use std::path::Path;
use std::time::Duration;

use acheron_core::stream::ExternalSubtitle;
use acheron_core::{CoreError, CoreResult};
use futures_util::StreamExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{args, process};

/// Last block of a text that will not grow any more.
const COMPLETE: &str = "NOTE complete\n";
const MAX_EXTERNAL_BYTES: usize = 8 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15);
const CONVERT_TIMEOUT: Duration = Duration::from_secs(10);

/// Moves all cues by `-offset` seconds and drops those that end before second 0.
///
/// ffmpeg writes the empty line between two cues together with the second one, so the newest cue of
/// a growing file counts as soon as its last line has ended.
pub fn shift(vtt: &str, offset: f64, is_complete: bool) -> String {
    let mut text = vtt.replace("\r\n", "\n");
    if !is_complete {
        text.truncate(text.rfind('\n').map_or(0, |end| end + 1));
    }
    let mut out = String::from("WEBVTT\n\n");
    for block in text.split("\n\n") {
        let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
        let Some((start, end, settings)) = lines.next().and_then(parse_timing) else {
            continue;
        };
        let end = end - offset;
        if end <= 0.0 {
            continue;
        }
        out.push_str(&timestamp(start - offset));
        out.push_str(" --> ");
        out.push_str(&timestamp(end));
        if !settings.is_empty() {
            out.push(' ');
            out.push_str(settings);
        }
        out.push('\n');
        for line in lines {
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    if is_complete {
        out.push_str(COMPLETE);
    }
    out
}

fn parse_timing(line: &str) -> Option<(f64, f64, &str)> {
    let (start, rest) = line.split_once("-->")?;
    let rest = rest.trim();
    let (end, settings) = rest.split_once(' ').unwrap_or((rest, ""));
    Some((
        parse_timestamp(start.trim())?,
        parse_timestamp(end)?,
        settings.trim(),
    ))
}

fn parse_timestamp(text: &str) -> Option<f64> {
    let parts: Vec<f64> = text
        .split(':')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    (2..=3)
        .contains(&parts.len())
        .then(|| parts.iter().fold(0.0, |total, part| total * 60.0 + part))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to 0 first.
fn timestamp(seconds: f64) -> String {
    let millis = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        millis / 3_600_000,
        millis / 60_000 % 60,
        millis / 1000 % 60,
        millis % 1000
    )
}

/// Downloads an external subtitle and converts it. The result keeps the times of the title.
pub async fn load_external(
    client: &reqwest::Client,
    ffmpeg: &Path,
    subtitle: &ExternalSubtitle,
) -> CoreResult<String> {
    let load = async {
        let bytes = tokio::time::timeout(DOWNLOAD_TIMEOUT, download(client, subtitle)).await??;
        tokio::time::timeout(CONVERT_TIMEOUT, convert(ffmpeg, &decode(&bytes))).await?
    };
    load.await.map_err(|error: anyhow::Error| {
        tracing::warn!(%error, "external subtitle failed");
        CoreError::Upstream("The subtitle could not be loaded.".into())
    })
}

async fn download(
    client: &reqwest::Client,
    subtitle: &ExternalSubtitle,
) -> anyhow::Result<Vec<u8>> {
    let response = client
        .get(subtitle.url.clone())
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(reqwest::Error::without_url)?;
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        bytes.extend_from_slice(&chunk.map_err(reqwest::Error::without_url)?);
        anyhow::ensure!(bytes.len() <= MAX_EXTERNAL_BYTES, "file too large");
    }
    Ok(bytes)
}

/// Old subtitle files are often not UTF-8.
fn decode(bytes: &[u8]) -> String {
    let utf16 = |convert: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks()
            .0
            .iter()
            .map(|pair| convert(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, ..] => utf16(u16::from_le_bytes),
        [0xfe, 0xff, ..] => utf16(u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
            Err(_) => bytes.iter().map(|b| char::from(*b)).collect(),
        },
    }
}

fn demuxer(text: &str) -> &'static str {
    let start = text.trim_start();
    if start.starts_with("WEBVTT") {
        "webvtt"
    } else if start.starts_with("[Script Info]") {
        "ass"
    } else {
        "srt"
    }
}

async fn convert(ffmpeg: &Path, text: &str) -> anyhow::Result<String> {
    let mut child = process::command(ffmpeg, &args::convert_subtitle(demuxer(text)))
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    let (Some(mut stdin), Some(mut stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        anyhow::bail!("ffmpeg without pipes");
    };
    let mut vtt = String::new();
    let ((), read, errors) = tokio::join!(
        async move {
            // ffmpeg may stop reading early; its exit status tells what went wrong.
            let _ = stdin.write_all(text.as_bytes()).await;
        },
        stdout.read_to_string(&mut vtt),
        process::tail(stderr)
    );
    read?;
    let status = child.wait().await?;
    anyhow::ensure!(status.success(), "ffmpeg failed: {errors}");
    anyhow::ensure!(vtt.contains("-->"), "no cues found");
    Ok(vtt)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VTT: &str = "WEBVTT\n\n00:02.000 --> 00:04.000\ntwo\n\n\
        00:12.000 --> 00:14.000 line:0\n<i>twelve</i>\nsecond\n\n01:00:00.250 --> 01:00:01.000\nlate\n\n";

    #[test]
    fn cues_move_with_the_offset() {
        assert_eq!(
            shift(VTT, 10.5, true),
            "WEBVTT\n\n00:00:01.500 --> 00:00:03.500 line:0\n<i>twelve</i>\nsecond\n\n\
             00:59:49.750 --> 00:59:50.500\nlate\n\nNOTE complete\n"
        );
    }

    #[test]
    fn a_running_cue_starts_at_zero() {
        assert!(shift(VTT, 13.0, true).contains("00:00:00.000 --> 00:00:01.000 line:0"));
    }

    #[test]
    fn half_written_cues_wait() {
        let end = VTT.find("second\n").unwrap() + "second\n".len();
        let newest = shift(&VTT[..end], 0.0, false);
        assert!(newest.ends_with("twelve</i>\nsecond\n\n"), "{newest}");
        let partial = shift(&VTT[..end + 10], 0.0, false);
        assert_eq!(partial, newest);
        assert_eq!(shift("", 0.0, false), "WEBVTT\n\n");
    }

    #[test]
    fn encodings_and_formats() {
        assert_eq!(decode(b"\xef\xbb\xbfa"), "a");
        assert_eq!(decode(b"\xff\xfea\0b\0"), "ab");
        assert_eq!(decode(b"f\xfcr"), "f\u{fc}r");
        assert_eq!(demuxer("\n[Script Info]\n"), "ass");
        assert_eq!(demuxer("WEBVTT\n"), "webvtt");
        assert_eq!(demuxer("1\n00:00:01,000 --> "), "srt");
    }
}
