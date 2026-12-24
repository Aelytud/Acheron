//! The few boxes of fragmented MP4 needed to cut segments at exact times.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unexpected MP4 structure: {0}")]
pub struct Malformed(&'static str);

type Parsed<T> = Result<T, Malformed>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    id: u32,
    timescale: u32,
    is_video: bool,
    default_duration: u32,
    default_flags: u32,
}

/// One `moof`; times in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    tracks: Vec<TrackFragment>,
}

#[derive(Debug, Clone, PartialEq)]
struct TrackFragment {
    is_video: bool,
    timescale: u32,
    /// Where the decode time is stored in the box.
    time_field: Range<usize>,
    decode_time: i64,
    duration: u64,
    starts_with_keyframe: bool,
}

impl TrackFragment {
    fn start(&self) -> f64 {
        self.decode_time as f64 / f64::from(self.timescale)
    }

    fn end(&self) -> f64 {
        self.start() + self.duration as f64 / f64::from(self.timescale)
    }
}

impl Fragment {
    /// Earliest time of all tracks. Players put exactly this time at second 0.
    pub fn earliest(&self) -> Option<f64> {
        self.tracks
            .iter()
            .map(TrackFragment::start)
            .reduce(f64::min)
    }

    /// Start and end of the picture.
    pub fn video(&self) -> Option<(f64, f64)> {
        let video = self.tracks.iter().find(|t| t.is_video)?;
        Some((video.start(), video.end()))
    }

    pub fn starts_with_keyframe(&self) -> bool {
        self.tracks
            .iter()
            .any(|t| t.is_video && t.starts_with_keyframe)
    }
}

/// Size of the header, type and total size of the box at the start of `head`. `None` as long as
/// `head` is too short.
pub fn box_header(head: &[u8]) -> Parsed<Option<(usize, [u8; 4], u64)>> {
    if head.len() < 8 {
        return Ok(None);
    }
    let kind = [head[4], head[5], head[6], head[7]];
    let (header, size) = match u32_at(head, 0)? {
        1 if head.len() < 16 => return Ok(None),
        1 => (16, u64_at(head, 8)?),
        size => (8, u64::from(size)),
    };
    if size < header as u64 {
        return Err(Malformed("box size"));
    }
    Ok(Some((header, kind, size)))
}

fn u32_at(data: &[u8], at: usize) -> Parsed<u32> {
    data.get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_be_bytes)
        .ok_or(Malformed("truncated box"))
}

fn u64_at(data: &[u8], at: usize) -> Parsed<u64> {
    data.get(at..at + 8)
        .and_then(|b| b.try_into().ok())
        .map(u64::from_be_bytes)
        .ok_or(Malformed("truncated box"))
}

/// Contents of all boxes in `range`.
fn children(data: &[u8], range: Range<usize>) -> Parsed<Vec<([u8; 4], Range<usize>)>> {
    let mut found = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let rest = data.get(at..range.end).ok_or(Malformed("box range"))?;
        let (header, kind, size) = box_header(rest)?.ok_or(Malformed("box header"))?;
        let size = usize::try_from(size).map_err(|_| Malformed("box size"))?;
        if size > rest.len() {
            return Err(Malformed("box size"));
        }
        found.push((kind, at + header..at + size));
        at += size;
    }
    Ok(found)
}

fn child(data: &[u8], range: &Range<usize>, kind: [u8; 4]) -> Parsed<Range<usize>> {
    children(data, range.clone())?
        .into_iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, r)| r)
        .ok_or(Malformed("missing box"))
}

/// Version of a full box: 1 has 64 bit times.
fn has_long_times(data: &[u8], body: &Range<usize>) -> Parsed<bool> {
    Ok(u32_at(data, body.start)? >> 24 == 1)
}

/// Reads a complete `moov` box.
pub fn parse_moov(moov: &[u8]) -> Parsed<Vec<Track>> {
    let body = child(moov, &(0..moov.len()), *b"moov")?;
    let parts = children(moov, body)?;
    let mut tracks = Vec::new();
    for (_, trak) in parts.iter().filter(|(kind, _)| kind == b"trak") {
        let tkhd = child(moov, trak, *b"tkhd")?;
        let mdia = child(moov, trak, *b"mdia")?;
        let mdhd = child(moov, &mdia, *b"mdhd")?;
        let hdlr = child(moov, &mdia, *b"hdlr")?;
        // Both boxes begin with the creation and modification time.
        let after_times = |body: &Range<usize>| {
            has_long_times(moov, body).map(|long| body.start + if long { 20 } else { 12 })
        };
        let timescale = u32_at(moov, after_times(&mdhd)?)?;
        if timescale == 0 {
            return Err(Malformed("timescale"));
        }
        tracks.push(Track {
            id: u32_at(moov, after_times(&tkhd)?)?,
            timescale,
            is_video: moov.get(hdlr.start + 8..hdlr.start + 12) == Some(b"vide"),
            default_duration: 0,
            default_flags: 0,
        });
    }
    for (_, mvex) in parts.iter().filter(|(kind, _)| kind == b"mvex") {
        for (_, trex) in children(moov, mvex.clone())?
            .iter()
            .filter(|(kind, _)| kind == b"trex")
        {
            let id = u32_at(moov, trex.start + 4)?;
            if let Some(track) = tracks.iter_mut().find(|t| t.id == id) {
                track.default_duration = u32_at(moov, trex.start + 12)?;
                track.default_flags = u32_at(moov, trex.start + 20)?;
            }
        }
    }
    if tracks.iter().any(|t| t.is_video) {
        Ok(tracks)
    } else {
        Err(Malformed("no video track"))
    }
}

/// Reads a complete `moof` box.
pub fn parse_moof(moof: &[u8], tracks: &[Track]) -> Parsed<Fragment> {
    let body = child(moof, &(0..moof.len()), *b"moof")?;
    let tracks = children(moof, body)?
        .into_iter()
        .filter(|(kind, _)| kind == b"traf")
        .map(|(_, traf)| parse_traf(moof, &traf, tracks))
        .collect::<Parsed<_>>()?;
    Ok(Fragment { tracks })
}

fn parse_traf(data: &[u8], traf: &Range<usize>, tracks: &[Track]) -> Parsed<TrackFragment> {
    const NON_SYNC: u32 = 0x1_0000;

    let tfhd = child(data, traf, *b"tfhd")?;
    let flags = u32_at(data, tfhd.start)?;
    let id = u32_at(data, tfhd.start + 4)?;
    let track = tracks
        .iter()
        .find(|t| t.id == id)
        .ok_or(Malformed("unknown track"))?;
    let mut default_duration = track.default_duration;
    let mut default_flags = track.default_flags;
    let mut at = tfhd.start + 8;
    // Optional fields in this order: data offset, description, duration, size, flags.
    for (bit, size) in [(0x1, 8), (0x2, 4), (0x8, 4), (0x10, 4), (0x20, 4)] {
        if flags & bit != 0 {
            match bit {
                0x8 => default_duration = u32_at(data, at)?,
                0x20 => default_flags = u32_at(data, at)?,
                _ => {}
            }
            at += size;
        }
    }

    let tfdt = child(data, traf, *b"tfdt")?;
    // Encoder delay makes ffmpeg write slightly negative times at the start of a title.
    let (time_field, decode_time) = if has_long_times(data, &tfdt)? {
        let time = u64_at(data, tfdt.start + 4)?;
        (tfdt.start + 4..tfdt.start + 12, time.cast_signed())
    } else {
        let time = u32_at(data, tfdt.start + 4)?;
        (
            tfdt.start + 4..tfdt.start + 8,
            i64::from(time.cast_signed()),
        )
    };

    let mut duration = 0u64;
    let mut first_flags = None;
    for (_, trun) in children(data, traf.clone())?
        .into_iter()
        .filter(|(kind, _)| kind == b"trun")
    {
        let flags = u32_at(data, trun.start)?;
        let samples = u32_at(data, trun.start + 4)?;
        let mut at = trun.start + 8;
        if flags & 0x1 != 0 {
            at += 4;
        }
        if flags & 0x4 != 0 {
            let value = u32_at(data, at)?;
            first_flags.get_or_insert(value);
            at += 4;
        }
        if flags & 0xf00 == 0 {
            duration += u64::from(samples) * u64::from(default_duration);
            continue;
        }
        for _ in 0..samples {
            // Optional fields per sample: duration, size, flags, composition offset.
            if flags & 0x100 != 0 {
                duration += u64::from(u32_at(data, at)?);
                at += 4;
            } else {
                duration += u64::from(default_duration);
            }
            if flags & 0x200 != 0 {
                at += 4;
            }
            if flags & 0x400 != 0 {
                let value = u32_at(data, at)?;
                first_flags.get_or_insert(value);
                at += 4;
            }
            if flags & 0x800 != 0 {
                at += 4;
            }
            if at > trun.end {
                return Err(Malformed("truncated samples"));
            }
        }
    }
    Ok(TrackFragment {
        is_video: track.is_video,
        timescale: track.timescale,
        time_field,
        decode_time,
        duration,
        starts_with_keyframe: first_flags.unwrap_or(default_flags) & NON_SYNC == 0,
    })
}

/// Moves the fragment so that `origin` (seconds) becomes 0, in the box and in `fragment`.
#[allow(clippy::cast_possible_truncation)] // Times of a title are far below 2^52 ticks.
pub fn rebase(moof: &mut [u8], fragment: &mut Fragment, origin: f64) {
    for track in &mut fragment.tracks {
        let shift = (origin * f64::from(track.timescale)).round() as i64;
        track.decode_time = (track.decode_time - shift).max(0);
        let bytes = track.decode_time.to_be_bytes();
        let field = &mut moof[track.time_field.clone()];
        field.copy_from_slice(&bytes[8 - field.len()..]);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn boxed(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = u32::try_from(body.len() + 8)
            .unwrap()
            .to_be_bytes()
            .to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    /// One video track, 1000 ticks per second.
    pub fn moov() -> Vec<u8> {
        let mdia = [
            boxed(*b"mdhd", &words(&[0, 0, 0, 1000, 0, 0])),
            boxed(*b"hdlr", &[&words(&[0, 0])[..], b"vide"].concat()),
        ]
        .concat();
        let trak = [
            boxed(*b"tkhd", &words(&[0, 0, 0, 1, 0])),
            boxed(*b"mdia", &mdia),
        ]
        .concat();
        boxed(
            *b"moov",
            &[
                boxed(*b"trak", &trak),
                boxed(*b"mvex", &boxed(*b"trex", &words(&[0, 1, 1, 40, 0, 0]))),
            ]
            .concat(),
        )
    }

    /// Two samples with a length of `millis` together.
    pub fn moof(time: i64, first_flags: u32, millis: u32) -> Vec<u8> {
        let mut tfdt = words(&[0x0100_0000]);
        tfdt.extend(time.to_be_bytes());
        let traf = [
            boxed(*b"tfhd", &words(&[0, 1])),
            boxed(*b"tfdt", &tfdt),
            boxed(*b"trun", &words(&[0x104, 2, first_flags, 40, millis - 40])),
        ]
        .concat();
        boxed(*b"moof", &boxed(*b"traf", &traf))
    }

    #[test]
    fn reads_and_moves_a_fragment() {
        let tracks = parse_moov(&moov()).unwrap();
        let mut data = moof(9000, 0, 100);
        let mut fragment = parse_moof(&data, &tracks).unwrap();
        assert_eq!(fragment.video(), Some((9.0, 9.1)));
        assert!(fragment.starts_with_keyframe());
        rebase(&mut data, &mut fragment, 8.5);
        assert_eq!(fragment.earliest(), Some(0.5));
        assert_eq!(parse_moof(&data, &tracks).unwrap(), fragment);
    }

    #[test]
    fn negative_times_survive() {
        let tracks = parse_moov(&moov()).unwrap();
        let mut data = moof(-23, 0x1_0000, 100);
        let mut fragment = parse_moof(&data, &tracks).unwrap();
        assert_eq!(fragment.earliest(), Some(-0.023));
        assert!(!fragment.starts_with_keyframe());
        rebase(&mut data, &mut fragment, -0.023);
        assert_eq!(fragment.earliest(), Some(0.0));
    }

    #[test]
    fn broken_boxes_are_errors() {
        let tracks = parse_moov(&moov()).unwrap();
        let data = moof(0, 0, 100);
        assert!(parse_moof(&data[..data.len() - 4], &tracks).is_err());
        assert!(parse_moof(&data, &[]).is_err());
        assert!(parse_moov(&data).is_err());
        assert!(box_header(&words(&[3, 0])).is_err());
        assert_eq!(box_header(&[0; 4]), Ok(None));
    }
}
