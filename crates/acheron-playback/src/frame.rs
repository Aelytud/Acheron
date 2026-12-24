//! A still picture out of a file.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use acheron_core::media::ImageSlot;
use acheron_core::playback::PlaybackInput;
use acheron_core::{CoreError, CoreResult};
use tokio::io::AsyncReadExt as _;

use crate::{args, process};

const TIMEOUT: Duration = Duration::from_secs(40);
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// ffmpeg looks at a few seconds and takes the most typical picture, which avoids black ones and
/// cuts. The poster is the middle of the picture.
fn filter(slot: ImageSlot) -> &'static str {
    match slot {
        ImageSlot::Poster => {
            "thumbnail=72,scale=600:900:force_original_aspect_ratio=increase:force_divisible_by=2,\
             crop=600:900,setsar=1"
        }
        ImageSlot::Background => "thumbnail=72,scale=w='min(1920,iw)':h=-2,setsar=1",
    }
}

pub async fn frame(
    ffmpeg: &Path,
    input: &PlaybackInput,
    at_secs: f64,
    slot: ImageSlot,
) -> CoreResult<Vec<u8>> {
    let at = format!(
        "{:.3}",
        if at_secs.is_finite() {
            at_secs.max(0.0)
        } else {
            0.0
        }
    );
    let mut arguments: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-ss"]
        .map(OsString::from)
        .into();
    arguments.push(at.into());
    arguments.extend(args::input(input)?);
    arguments.extend(
        [
            "-map",
            "0:V:0",
            "-an",
            "-sn",
            "-dn",
            "-vf",
            filter(slot),
            "-frames:v",
            "1",
            "-pix_fmt",
            "yuvj420p",
            "-c:v",
            "mjpeg",
            "-q:v",
            "3",
            "-f",
            "image2pipe",
            "pipe:1",
        ]
        .map(OsString::from),
    );
    let run = async {
        let mut child = process::command(ffmpeg, &arguments)
            .spawn()
            .map_err(|e| anyhow::anyhow!("cannot start ffmpeg: {e}"))?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let mut picture = Vec::new();
        let (read, errors) = tokio::join!(
            async {
                match stdout {
                    Some(out) => out.take(MAX_BYTES).read_to_end(&mut picture).await,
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
        if !status.success() || picture.is_empty() {
            tracing::debug!(%status, errors, "no picture");
            return Err(CoreError::Upstream(
                "No picture could be taken at this place.".into(),
            ));
        }
        Ok(picture)
    };
    tokio::time::timeout(TIMEOUT, run)
        .await
        .unwrap_or_else(|_| {
            Err(CoreError::Upstream(
                "The file did not answer in time.".into(),
            ))
        })
}
