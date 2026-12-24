//! Cuts the output of ffmpeg into HLS segments.
//!
//! ffmpeg writes fragmented MP4 into a pipe instead of using its own HLS muxer. That solves the
//! throttling: when enough is ready ahead of the player, Acheron stops reading, the pipe fills up
//! and ffmpeg waits, however long the user pauses. `-readrate` would go on filling the disk during
//! a pause. It also gives the exact time of every fragment, and segments behind the player can be
//! deleted because the playlist is written here.
//!
//! # Disk use
//!
//! A session never holds more than its budget. A quarter each is for the segments before the
//! playhead (the segment requested last), the segment at the playhead, those after it, and the one
//! being written. A segment is closed at the first fragment after an eighth, and a fragment larger
//! than an eighth ends the session, so one segment fits into its quarter.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;

use acheron_core::ports::MediaBody;
use acheron_core::{CoreError, CoreResult};
use tokio::fs::File;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::sync::watch;

use crate::args::SEGMENT_SECS;
use crate::{body, fmp4, process};

/// Segments of all sessions together. The volume should be a few GiB larger.
const TOTAL_BYTES: u64 = 15 * 1024 * 1024 * 1024;
/// Conversion pauses with this much ready after the segment requested last.
const AHEAD_SECS: f64 = 60.0;
/// Kept before the segment requested last, so that short jumps back need no new session.
const BEHIND_SECS: f64 = 300.0;
/// A segment ends at a keyframe unless there is none for this long.
const MAX_SEGMENT_SECS: f64 = 30.0;
/// How long a request waits for something that is being written.
const WAIT: Duration = Duration::from_secs(20);
/// Header boxes are kept in memory; real ones are far smaller.
const MAX_HEADER_BOX: u64 = 32 * 1024 * 1024;

const PLAYLIST_TYPE: &str = "application/vnd.apple.mpegurl";
const SEGMENT_TYPE: &str = "video/mp4";

const STOPPED: &str = "The source stopped responding.";
const SLOW: &str = "The source is too slow.";

/// Bytes one session may keep on disk.
pub fn session_budget(max_sessions: usize) -> u64 {
    TOTAL_BYTES / (max_sessions as u64).max(1)
}

#[derive(Debug, Clone, PartialEq)]
struct Segment {
    number: u64,
    start: f64,
    end: f64,
    bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Complete,
    Failed,
    /// The session was closed.
    Closed,
}

#[derive(Debug)]
struct State {
    /// Title second of media time 0, known with the first fragment.
    origin: Option<f64>,
    segments: VecDeque<Segment>,
    /// Number of the segment requested last.
    playhead: u64,
    ending: Option<Ending>,
}

impl State {
    fn new() -> Self {
        Self {
            origin: None,
            segments: VecDeque::new(),
            playhead: 1,
            ending: None,
        }
    }

    fn position(&self) -> f64 {
        self.segments
            .iter()
            .find(|s| s.number == self.playhead)
            .map_or(0.0, |s| s.start)
    }

    fn has_room(&self, budget: u64) -> bool {
        let position = self.position();
        let ahead = self.segments.iter().filter(|s| s.number > self.playhead);
        ahead.map(|s| s.bytes).sum::<u64>() < budget / 4
            && self
                .segments
                .back()
                .is_none_or(|last| last.end - position < AHEAD_SECS)
    }

    /// Removes the oldest segments and returns their numbers.
    fn evict(&mut self, budget: u64) -> Vec<u64> {
        let position = self.position();
        let mut behind: u64 = self
            .segments
            .iter()
            .filter(|s| s.number < self.playhead)
            .map(|s| s.bytes)
            .sum();
        let mut removed = Vec::new();
        while let Some(first) = self.segments.front() {
            let is_old = position - first.end > BEHIND_SECS || behind > budget / 4;
            if first.number >= self.playhead || !is_old {
                break;
            }
            behind -= first.bytes;
            removed.push(first.number);
            self.segments.pop_front();
        }
        removed
    }
}

/// Names a client may ask for.
#[derive(Debug, PartialEq, Eq)]
enum Name {
    Playlist,
    Init,
    Segment(u64),
}

impl Name {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "index.m3u8" => Some(Self::Playlist),
            "init.mp4" => Some(Self::Init),
            _ => {
                let number = name.strip_suffix(".m4s")?.parse().ok()?;
                // Only the exact spelling, no signs or extra zeros.
                (segment_name(number) == name).then_some(Self::Segment(number))
            }
        }
    }
}

fn segment_name(number: u64) -> String {
    format!("{number:05}.m4s")
}

pub struct Hls {
    state: watch::Sender<State>,
    dir: PathBuf,
    /// Requested start, title seconds.
    start_secs: f64,
    budget: u64,
}

impl Hls {
    pub fn new(dir: PathBuf, start_secs: f64, budget: u64) -> Self {
        Self {
            state: watch::Sender::new(State::new()),
            dir,
            start_secs,
            budget,
        }
    }

    /// Waits for the first fragment and returns the title second of media time 0.
    pub async fn origin(&self) -> CoreResult<f64> {
        let mut state = self.state.subscribe();
        let state = state
            .wait_for(|s| s.origin.is_some() || s.ending.is_some())
            .await
            .map_err(anyhow::Error::from)?;
        state
            .origin
            .ok_or_else(|| CoreError::Upstream("The source could not be played.".into()))
    }

    /// ffmpeg reached the end, the subtitle files will not grow any more.
    pub fn has_ended(&self) -> bool {
        self.state.borrow().ending.is_some()
    }

    pub fn close(&self) {
        self.state.send_modify(|s| s.ending = Some(Ending::Closed));
    }

    pub async fn serve(&self, name: &str) -> CoreResult<MediaBody> {
        let not_found = || CoreError::NotFound("segment".into());
        let file = match Name::parse(name).ok_or_else(not_found)? {
            Name::Playlist => {
                self.wait(|s| !s.segments.is_empty()).await?;
                let state = self.state.borrow();
                return match state.ending {
                    Some(Ending::Failed) => Err(CoreError::Upstream(STOPPED.into())),
                    Some(Ending::Closed) => Err(CoreError::NotFound("session".into())),
                    _ => Ok(body::text(PLAYLIST_TYPE, self.playlist(&state))),
                };
            }
            Name::Init => {
                self.wait(|s| s.origin.is_some()).await?;
                "init.mp4".to_owned()
            }
            Name::Segment(number) => {
                {
                    let state = self.state.borrow();
                    let first = state.segments.front().map_or(1, |s| s.number);
                    let next = state.segments.back().map_or(1, |s| s.number + 1);
                    if number < first || number > next {
                        return Err(not_found());
                    }
                }
                self.wait(|s| s.segments.back().is_some_and(|last| last.number >= number))
                    .await?;
                self.state.send_modify(|s| {
                    if s.segments.iter().any(|s| s.number == number) {
                        s.playhead = number;
                    }
                });
                segment_name(number)
            }
        };
        body::whole_file(&self.dir.join(file), SEGMENT_TYPE)
            .await
            .map_err(|_| not_found())
    }

    async fn wait(&self, ready: impl Fn(&State) -> bool) -> CoreResult<()> {
        let mut state = self.state.subscribe();
        let state = tokio::time::timeout(WAIT, state.wait_for(|s| ready(s) || s.ending.is_some()))
            .await
            .map_err(|_| CoreError::Upstream(SLOW.into()))?
            .map_err(anyhow::Error::from)?;
        if ready(&state) {
            return Ok(());
        }
        Err(match state.ending {
            Some(Ending::Failed) => CoreError::Upstream(STOPPED.into()),
            _ => CoreError::NotFound("segment".into()),
        })
    }

    /// A growing playlist without `EXT-X-PLAYLIST-TYPE:EVENT`, because that type forbids removing
    /// old segments. The seekable range of the media element shows what is still there.
    fn playlist(&self, state: &State) -> String {
        let target = state
            .segments
            .iter()
            .map(|s| s.end - s.start)
            .fold(f64::from(SEGMENT_SECS), f64::max)
            .ceil();
        let first = state.segments.front().map_or(1, |s| s.number);
        let mut text = format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:{first}\n"
        );
        if first == 1 {
            // Without it players start near the end of a playlist that is still growing.
            let offset = (self.start_secs - state.origin.unwrap_or(self.start_secs)).max(0.0);
            let _ = writeln!(text, "#EXT-X-START:TIME-OFFSET={offset:.3},PRECISE=YES");
        }
        text.push_str("#EXT-X-MAP:URI=\"init.mp4\"\n");
        for segment in &state.segments {
            let _ = writeln!(
                text,
                "#EXTINF:{:.6},\n{}",
                segment.end - segment.start,
                segment_name(segment.number)
            );
        }
        if state.ending == Some(Ending::Complete) {
            text.push_str("#EXT-X-ENDLIST\n");
        }
        text
    }

    /// Runs until ffmpeg ends. Dropping the future kills ffmpeg.
    pub async fn run(&self, mut child: Child, duration_secs: Option<f64>) {
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            return;
        };
        let (cut, errors) = tokio::join!(
            async {
                let result = self.cut(stdout).await;
                if result.is_err() {
                    // Nobody reads the pipe any more.
                    let _ = child.start_kill();
                }
                result
            },
            process::tail(stderr)
        );
        let status = child.wait().await;
        let end = {
            let state = self.state.borrow();
            let origin = state.origin.unwrap_or_default();
            state.segments.back().map(|s| s.end + origin)
        };
        let is_short = end.is_none_or(|end| ends_too_early(end, duration_secs, &errors));
        let ending = if cut.is_ok() && status.as_ref().is_ok_and(ExitStatus::success) && !is_short {
            Ending::Complete
        } else {
            tracing::warn!(
                status = ?status.ok(),
                error = cut.err().map(|e| e.to_string()),
                errors,
                "ffmpeg ended early"
            );
            metrics::counter!("acheron_playback_errors_total", "stage" => "stream").increment(1);
            Ending::Failed
        };
        self.state.send_modify(|s| s.ending = Some(ending));
    }

    async fn cut(&self, output: impl AsyncRead + Unpin) -> anyhow::Result<()> {
        let mut reader = BufReader::with_capacity(256 * 1024, output);
        let mut init = Vec::new();
        let mut tracks = Vec::new();
        let mut current: Option<OpenSegment> = None;
        let mut number = 1;
        while let Some((head, kind, rest)) = next_box(&mut reader).await? {
            match &kind {
                b"ftyp" | b"moov" => {
                    let whole = read_whole(&mut reader, head, rest).await?;
                    init.extend_from_slice(&whole);
                    if &kind == b"moov" {
                        tracks = fmp4::parse_moov(&whole)?;
                        tokio::fs::write(self.dir.join("init.mp4"), &init).await?;
                    }
                }
                b"moof" => {
                    let mut whole = read_whole(&mut reader, head, rest).await?;
                    let mut fragment = fmp4::parse_moof(&whole, &tracks)?;
                    let known = self.state.borrow().origin;
                    let origin = known.or(fragment.earliest()).unwrap_or_default();
                    fmp4::rebase(&mut whole, &mut fragment, origin);
                    if known.is_none() {
                        self.state.send_modify(|s| s.origin = Some(origin));
                    }
                    let video = fragment.video();
                    if let Some(open) = current.take_if(|open| self.is_full(open, &fragment)) {
                        self.publish(open, video.map(|v| v.0)).await?;
                        number += 1;
                        self.make_room().await?;
                    }
                    let open = match &mut current {
                        Some(open) => open,
                        None => current.insert(
                            OpenSegment::create(&self.dir, number, video.map_or(0.0, |v| v.0))
                                .await?,
                        ),
                    };
                    if let Some((_, end)) = video {
                        open.end = open.end.max(end);
                    }
                    open.file.write_all(&whole).await?;
                    open.bytes += whole.len() as u64;
                    open.fragment_bytes = whole.len() as u64;
                }
                b"mdat" => {
                    let open = current
                        .as_mut()
                        .ok_or_else(|| anyhow::anyhow!("media data without a fragment"))?;
                    let size = head.len() as u64 + rest;
                    anyhow::ensure!(
                        open.fragment_bytes + size <= self.budget / 8,
                        "bitrate too high for the disk budget"
                    );
                    open.file.write_all(&head).await?;
                    copy_exactly(&mut reader, &mut open.file, rest).await?;
                    open.bytes += size;
                }
                _ => copy_exactly(&mut reader, &mut tokio::io::sink(), rest).await?,
            }
        }
        if let Some(open) = current {
            self.publish(open, None).await?;
        }
        Ok(())
    }

    /// Whether the segment ends before the next fragment.
    fn is_full(&self, open: &OpenSegment, next: &fmp4::Fragment) -> bool {
        if open.bytes >= self.budget / 8 {
            return true;
        }
        let Some((start, _)) = next.video() else {
            return false;
        };
        // Half a second of tolerance for keyframes that come a little early.
        let length = start - open.start;
        length >= MAX_SEGMENT_SECS
            || (length >= f64::from(SEGMENT_SECS) - 0.5 && next.starts_with_keyframe())
    }

    async fn publish(&self, mut open: OpenSegment, next_start: Option<f64>) -> std::io::Result<()> {
        open.file.flush().await?;
        self.state.send_modify(|s| {
            s.segments.push_back(Segment {
                number: open.number,
                start: open.start,
                end: next_start.unwrap_or(open.end),
                bytes: open.bytes,
            });
        });
        Ok(())
    }

    /// Waits until the player has caught up, then deletes what is far behind it.
    async fn make_room(&self) -> anyhow::Result<()> {
        self.state
            .subscribe()
            .wait_for(|s| s.has_room(self.budget))
            .await?;
        let mut removed = Vec::new();
        self.state.send_modify(|s| removed = s.evict(self.budget));
        for number in removed {
            tokio::fs::remove_file(self.dir.join(segment_name(number))).await?;
        }
        Ok(())
    }
}

/// ffmpeg also ends normally when a connection breaks for good. Some files state a wrong length, so
/// a small gap only counts together with a read error.
fn ends_too_early(end: f64, duration: Option<f64>, errors: &str) -> bool {
    let Some(duration) = duration else {
        return errors.contains("Error during demuxing");
    };
    let missing = duration - end;
    let has_read_error =
        errors.contains("Error during demuxing") || errors.contains("Input/output error");
    missing > 10.0 + duration * 0.05 || (missing > 10.0 && has_read_error)
}

struct OpenSegment {
    file: File,
    number: u64,
    start: f64,
    end: f64,
    bytes: u64,
    /// Size of the header of the fragment written last.
    fragment_bytes: u64,
}

impl OpenSegment {
    async fn create(dir: &Path, number: u64, start: f64) -> std::io::Result<Self> {
        Ok(Self {
            file: File::create(dir.join(segment_name(number))).await?,
            number,
            start,
            end: start,
            bytes: 0,
            fragment_bytes: 0,
        })
    }
}

/// Header bytes, type and remaining size of the next box, `None` at the end.
async fn next_box(
    reader: &mut (impl AsyncRead + Unpin),
) -> anyhow::Result<Option<(Vec<u8>, [u8; 4], u64)>> {
    let mut head = vec![0; 8];
    let first = reader.read(&mut head).await?;
    if first == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut head[first..]).await?;
    loop {
        if let Some((header, kind, size)) = fmp4::box_header(&head)? {
            return Ok(Some((head, kind, size - header as u64)));
        }
        head.resize(16, 0);
        reader.read_exact(&mut head[8..]).await?;
    }
}

async fn read_whole(
    reader: &mut (impl AsyncRead + Unpin),
    mut head: Vec<u8>,
    rest: u64,
) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(rest <= MAX_HEADER_BOX, "header box too large");
    copy_exactly(reader, &mut head, rest).await?;
    Ok(head)
}

async fn copy_exactly(
    reader: &mut (impl AsyncRead + Unpin),
    writer: &mut (impl AsyncWrite + Unpin),
    length: u64,
) -> anyhow::Result<()> {
    let copied = tokio::io::copy(&mut reader.take(length), writer).await?;
    anyhow::ensure!(copied == length, "output ended inside a box");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::fmp4::tests::{boxed, moof, moov};

    const MIB: u64 = 1024 * 1024;

    fn state(count: u64, playhead: u64, bytes: u64) -> State {
        State {
            origin: Some(0.0),
            segments: (0..count)
                .map(|n| Segment {
                    number: n + 1,
                    start: n as f64 * 4.0,
                    end: (n + 1) as f64 * 4.0,
                    bytes,
                })
                .collect(),
            playhead,
            ending: None,
        }
    }

    #[test]
    fn only_known_names_are_accepted() {
        assert_eq!(Name::parse("index.m3u8"), Some(Name::Playlist));
        assert_eq!(Name::parse("init.mp4"), Some(Name::Init));
        assert_eq!(Name::parse("00012.m4s"), Some(Name::Segment(12)));
        assert_eq!(Name::parse("123456.m4s"), Some(Name::Segment(123_456)));
        for bad in [
            "",
            "..",
            "../init.mp4",
            "12.m4s",
            "+0012.m4s",
            "000012.m4s",
            "/etc/passwd",
            "..%2finit.mp4",
            "sub-3.vtt",
            "00001.m4s/..",
            "INDEX.M3U8",
        ] {
            assert_eq!(Name::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn production_follows_the_player() {
        assert!(state(14, 1, 1).has_room(1024));
        assert!(!state(15, 1, 1).has_room(1024));
        assert!(state(15, 3, 1).has_room(1024));
        assert!(State::new().has_room(1024));
        // By size: 40 MB per segment (80 Mbit/s), a quarter of the budget is 320 MB.
        let budget = session_budget(12);
        assert!(state(8, 1, 40_000_000).has_room(budget));
        assert!(!state(10, 1, 40_000_000).has_room(budget));
    }

    #[test]
    fn old_segments_are_removed() {
        let mut long = state(200, 176, 1);
        assert_eq!(long.evict(1024).len(), 99);
        assert_eq!(long.segments.front().unwrap().number, 100);
        assert_eq!(state(80, 76, 1).evict(1024).len(), 0);
        let mut large = state(40, 30, 40_000_000);
        assert_eq!(large.evict(session_budget(12)).len(), 21);
    }

    #[test]
    fn playlist_starts_at_the_wanted_position() {
        let hls = Hls::new("/x".into(), 12.0, MIB);
        let mut s = state(2, 1, 1);
        s.origin = Some(9.5);
        s.segments[1].end = 14.2;
        let text = hls.playlist(&s);
        assert!(text.contains("#EXT-X-START:TIME-OFFSET=2.500,PRECISE=YES\n"));
        assert!(text.contains("#EXT-X-TARGETDURATION:11\n"));
        assert!(text.contains("#EXTINF:4.000000,\n00001.m4s\n"));
        assert!(!text.contains("ENDLIST"));
        s.segments.pop_front();
        s.ending = Some(Ending::Complete);
        let text = hls.playlist(&s);
        assert!(text.contains("#EXT-X-MEDIA-SEQUENCE:2\n") && !text.contains("X-START"));
        assert!(text.ends_with("#EXT-X-ENDLIST\n"));
    }

    #[test]
    fn early_ends() {
        let film = Some(7200.0);
        assert!(!ends_too_early(7195.0, film, "Input/output error"));
        assert!(!ends_too_early(7000.0, film, ""));
        assert!(ends_too_early(7000.0, film, "x: Input/output error"));
        assert!(ends_too_early(6000.0, film, ""));
        assert!(!ends_too_early(6000.0, None, ""));
    }

    #[test]
    fn all_sessions_together_stay_below_the_volume() {
        for sessions in [1, 12, 40] {
            assert!(session_budget(sessions) * sessions as u64 <= 15 * 1024 * MIB);
        }
    }

    fn used(dir: &Path) -> u64 {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| Some(e.ok()?.metadata().ok()?.len()))
            .sum()
    }

    /// A client that plays forward, jumps back and pauses, with fragments of very different size
    /// up to the largest allowed one: the directory never exceeds the budget.
    #[tokio::test]
    async fn disk_use_stays_within_the_budget() {
        const FRAGMENTS: u32 = 400;
        let budget = 4 * MIB;
        let dir = tempfile::tempdir().unwrap();
        let hls = Arc::new(Hls::new(dir.path().into(), 0.0, budget));
        let (mut writer, reader) = tokio::io::duplex(64 * 1024);
        let source = tokio::spawn(async move {
            writer.write_all(&moov()).await.unwrap();
            for n in 0..FRAGMENTS {
                // Fragments of 2 s, a keyframe every third one.
                let header = moof(i64::from(n) * 2000, u32::from(n % 3 != 0) << 16, 2000);
                let largest = usize::try_from(budget / 8).unwrap() - header.len() - 8;
                let size = [largest, 1000, largest, largest / 3][n as usize % 4];
                writer.write_all(&header).await.unwrap();
                writer
                    .write_all(&boxed(*b"mdat", &vec![0; size]))
                    .await
                    .unwrap();
            }
        });
        let cutter = tokio::spawn({
            let hls = hls.clone();
            async move { hls.cut(reader).await }
        });

        let mut most = 0;
        let mut number = 1;
        let mut steps = 0;
        while !cutter.is_finished() {
            hls.serve(&segment_name(number)).await.unwrap();
            steps += 1;
            for _ in 0..4 {
                most = most.max(used(dir.path()));
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            let (first, last) = {
                let state = hls.state.borrow();
                let number = |s: Option<&Segment>| s.unwrap().number;
                (
                    number(state.segments.front()),
                    number(state.segments.back()),
                )
            };
            number = if steps % 7 == 0 {
                first
            } else {
                (number + 1).min(last)
            };
        }
        cutter.await.unwrap().unwrap();
        source.await.unwrap();
        assert!(most <= budget, "{most} of {budget}");
        assert!(
            most > budget / 2,
            "the test did not fill the budget: {most}"
        );
        assert!(hls.state.borrow().segments.front().unwrap().number > 1);
    }

    #[tokio::test]
    async fn a_fragment_beyond_the_budget_ends_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let hls = Hls::new(dir.path().into(), 0.0, 8000);
        let stream = [moov(), moof(0, 0, 2000), boxed(*b"mdat", &[0; 1000])].concat();
        assert!(hls.cut(&stream[..]).await.is_err());
        assert!(used(dir.path()) < 1000);
    }
}
