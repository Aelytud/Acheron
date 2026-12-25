//! Still pictures out of a file.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use acheron_core::media::Focus;
use acheron_core::playback::{Canvas, Frame, FrameShape, PlaybackInput, Shot};
use acheron_core::{CoreError, CoreResult};
use tokio::io::AsyncReadExt as _;

use crate::still::Still;
use crate::{args, process};

const TIMEOUT: Duration = Duration::from_secs(40);
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Width of the copy that is judged.
const SMALL: u32 = 320;

fn cut_bars(canvas: &Canvas) -> Option<String> {
    let (width, height) = (
        1.0 - canvas.left - canvas.right,
        1.0 - canvas.top - canvas.bottom,
    );
    (width < 1.0 || height < 1.0).then(|| {
        format!(
            "crop=iw*{width:.4}:ih*{height:.4}:iw*{:.4}:ih*{:.4}",
            canvas.left, canvas.top
        )
    })
}

/// The same point, counted from the edges of a smaller part.
fn inside(focus: Focus, from: &Canvas, to: &Canvas) -> Focus {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let moved = |at: u8, (a, b): (f64, f64), (c, d): (f64, f64)| {
        let place = a + f64::from(at) / 100.0 * (1.0 - a - b);
        ((place - c) / (1.0 - c - d) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8
    };
    Focus {
        x: moved(focus.x, (from.left, from.right), (to.left, to.right)),
        y: moved(focus.y, (from.top, from.bottom), (to.top, to.bottom)),
    }
}

/// A picture taken upright stands in front of a blurred copy that fills the width.
const WIDE: &str = "scale=w='min(1920,iw)':h=-2";
const UPRIGHT: &str = "split[a][b];\
    [a]scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080,\
    gblur=sigma=42,eq=brightness=-0.08:saturation=0.8[back];\
    [b]scale=-2:1080[front];[back][front]overlay=x='W*0.7-w/2':y=0";

fn shape(shape: FrameShape, focus: Focus, is_upright: bool) -> String {
    // The largest part with these proportions around the focus.
    let cut = |(across, down): (u32, u32), (width, height): (u32, u32)| {
        let (x, y) = (f64::from(focus.x) / 100.0, f64::from(focus.y) / 100.0);
        format!(
            "crop=w='min(iw,ih*{across}/{down})':h='min(ih,iw*{down}/{across})':\
             x='clip({x}*iw-ow/2,0,iw-ow)':y='clip({y}*ih-oh/2,0,ih-oh)',scale={width}:{height}"
        )
    };
    match shape {
        FrameShape::Poster => cut((2, 3), (600, 900)),
        FrameShape::Background if is_upright => UPRIGHT.to_owned(),
        FrameShape::Background => WIDE.to_owned(),
        FrameShape::Scene => cut((16, 9), (640, 360)),
    }
}

/// A small copy of the picture, with its bars.
pub async fn small(
    ffmpeg: &Path,
    input: &PlaybackInput,
    at_secs: f64,
    keyframe: bool,
) -> CoreResult<Still> {
    let filter = format!("scale={SMALL}:-2,setsar=1");
    let bytes = run(ffmpeg, input, (at_secs, keyframe), &filter, "ppm").await?;
    Still::from_ppm(&bytes).ok_or_else(|| CoreError::Upstream(NOTHING.into()))
}

pub async fn frame(
    ffmpeg: &Path,
    input: &PlaybackInput,
    canvas: &Canvas,
    shot: Shot,
    wanted: FrameShape,
    can_tonemap: bool,
) -> CoreResult<Frame> {
    let place = (shot.at_secs, shot.keyframe);
    let still = small(ffmpeg, input, shot.at_secs, shot.keyframe).await?;
    let whole = canvas;
    let canvas = &still.own_canvas(whole);
    let still = still.without_bars(canvas);
    let focus = shot
        .focus
        .map_or_else(|| still.judge().focus, |focus| inside(focus, whole, canvas));
    let is_upright = still.height > still.width;

    let mut chain = Vec::new();
    if canvas.interlaced {
        chain.push("yadif".to_owned());
    }
    chain.extend(cut_bars(canvas));
    chain.push(shape(wanted, focus, is_upright));
    if let Some(transfer) = &canvas.hdr {
        chain.push(args::to_sdr(transfer, can_tonemap));
    }
    chain.push("setsar=1,format=yuvj420p".to_owned());
    let bytes = run(ffmpeg, input, place, &chain.join(","), "mjpeg").await?;
    let focus = if wanted == FrameShape::Background && is_upright {
        Focus { x: 70, y: focus.y }
    } else {
        focus
    };
    Ok(Frame { bytes, focus })
}

const NOTHING: &str = "No picture could be taken at this place.";

async fn run(
    ffmpeg: &Path,
    input: &PlaybackInput,
    (at_secs, keyframe): (f64, bool),
    filter: &str,
    codec: &str,
) -> CoreResult<Vec<u8>> {
    let at = if at_secs.is_finite() {
        at_secs.max(0.0)
    } else {
        0.0
    };
    let mut arguments: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error"]
        .map(OsString::from)
        .into();
    if keyframe {
        arguments.extend(["-noaccurate_seek", "-skip_frame", "nokey"].map(OsString::from));
    }
    arguments.extend(["-ss".into(), format!("{at:.3}").into()]);
    arguments.extend(args::input(input)?);
    arguments.extend(
        [
            "-map",
            "0:V:0",
            "-an",
            "-sn",
            "-dn",
            "-vf",
            filter,
            "-frames:v",
            "1",
            "-c:v",
            codec,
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
            return Err(CoreError::Upstream(NOTHING.into()));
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
