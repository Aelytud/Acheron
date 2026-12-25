//! Playback engine: decides how a source reaches the browser and runs ffmpeg for it.
//!
//! [`FfmpegPlayer`] implements [`acheron_core::ports::Player`]. A `direct` session relays the file,
//! every other session is one ffmpeg process whose fragmented MP4 is cut into HLS segments here.

mod args;
mod body;
mod decision;
mod direct;
mod faces;
mod fmp4;
mod frame;
mod hls;
mod language;
mod look;
mod player;
mod probe;
mod process;
mod session;
mod still;
mod subtitles;

pub use player::FfmpegPlayer;
