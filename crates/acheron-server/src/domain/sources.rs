//! Choice of a remote source.

use acheron_core::language;
use acheron_core::playback::ClientCapabilities;
use acheron_core::stream::{ResolvedStream, StreamInfo};

/// The kind of source that was played before.
#[derive(Debug, Clone, Copy)]
pub enum Before<'a> {
    /// In the running player, one episode after the other: goes on the same way.
    Now(&'a str),
    /// Some other day: goes on the same way unless other sources fit the wanted languages better.
    Earlier(Option<&'a str>),
}

/// What the browser of the person can show.
#[derive(Debug, Clone, Copy)]
pub struct Screen<'a> {
    pub capabilities: &'a ClientCapabilities,
    pub max_height: Option<u32>,
}

impl Screen<'_> {
    /// Good picture without conversion on the server. That one ends at 1080p, so a larger source
    /// that needs it has no advantage. What is not known counts as no.
    fn shows(&self, info: &StreamInfo) -> bool {
        const GOOD: u32 = 1080;
        let limit = [self.max_height, self.capabilities.max_height]
            .into_iter()
            .flatten()
            .filter(|h| *h > 0)
            .min()
            .unwrap_or(u32::MAX);
        let has = |tags: &[&str]| {
            info.visual_tags
                .iter()
                .any(|t| tags.iter().any(|tag| t.starts_with(tag)))
        };
        let codec = match info.encode.as_deref() {
            Some("AVC") if !has(&["10bit"]) => "h264",
            Some("HEVC") => "hevc",
            Some("AV1") => "av1",
            _ => return false,
        };
        let height: Option<u32> = info
            .resolution
            .as_deref()
            .and_then(|r| r.strip_suffix('p')?.parse().ok());
        self.capabilities.video_codecs.iter().any(|c| c == codec)
            && (self.capabilities.hdr || !has(&["HDR", "DV", "HLG"]))
            && height.is_some_and(|h| h <= limit && h >= limit.min(GOOD))
    }
}

/// Most promising first: sources that start at once, then those in the most wanted language, then
/// those the browser shows as they are, then the order of `AIOStreams`.
pub fn rank(
    mut streams: Vec<ResolvedStream>,
    before: Before<'_>,
    wanted: &[String],
    screen: Screen<'_>,
) -> Vec<ResolvedStream> {
    let place = |s: &ResolvedStream| {
        (
            language_place(&s.info.languages, wanted),
            !screen.shows(&s.info),
        )
    };
    let best = streams.iter().map(place).min();
    streams.sort_by_cached_key(|s| {
        let group = s.info.binge_group.as_deref();
        let goes_on = match before {
            Before::Now(b) => group == Some(b),
            Before::Earlier(b) => b.is_some() && group == b && Some(place(s)) == best,
        };
        (!goes_on, s.info.cached != Some(true), place(s))
    });
    streams
}

/// Whether a source says or hints that it holds the most wanted language. Without any label it
/// claims nothing.
pub fn claims(info: &StreamInfo, wanted: &[String]) -> bool {
    !wanted.is_empty() && !info.languages.is_empty() && language_place(&info.languages, wanted) <= 1
}

/// How well the languages of a file fit, smaller is better. Releases say nothing about English,
/// and `Multi` or `Dual Audio` may well hold the wanted language.
pub fn language_place(spoken: &[String], wanted: &[String]) -> usize {
    let is_several = |l: &String| {
        let l = l.to_ascii_lowercase();
        l.starts_with("multi") || l.starts_with("dual")
    };
    let several = spoken.iter().any(is_several);
    let codes: Vec<String> = spoken
        .iter()
        .filter_map(|l| language::normalize(l))
        .collect();
    let speaks =
        |code: &String| codes.contains(code) || (code == "en" && (several || codes.is_empty()));
    match wanted.iter().position(speaks) {
        Some(0) => 0,
        _ if several => 1,
        Some(place) => place + 1,
        None => usize::MAX,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use acheron_core::stream::{StreamInfo, StreamLocation, StreamOrigin};

    use super::*;

    fn stream(id: &str, group: Option<&str>, cached: Option<bool>) -> ResolvedStream {
        ResolvedStream {
            info: StreamInfo {
                id: id.into(),
                origin: StreamOrigin::Remote,
                filename: None,
                resolution: None,
                quality: None,
                encode: None,
                visual_tags: Vec::new(),
                audio_tags: Vec::new(),
                languages: Vec::new(),
                size_bytes: None,
                addon: None,
                service: None,
                cached,
                binge_group: group.map(Into::into),
            },
            location: StreamLocation::Remote {
                url: "http://upstream.test/x".parse().unwrap(),
                headers: BTreeMap::new(),
            },
            subtitles: Vec::new(),
        }
    }

    fn screen(capabilities: &ClientCapabilities) -> Screen<'_> {
        Screen {
            capabilities,
            max_height: None,
        }
    }

    #[test]
    fn what_needs_no_conversion_comes_first_within_a_language() {
        let source = |id: &str, size: &str, encode: &str, tags: &[&str], language: &str| {
            let mut stream = stream(id, None, Some(true));
            stream.info.resolution = Some(size.into());
            stream.info.encode = Some(encode.into());
            stream.info.visual_tags = tags.iter().map(ToString::to_string).collect();
            stream.info.languages = vec![language.into()];
            stream
        };
        let order = |codecs: &[&str], hdr, max_height| -> Vec<String> {
            let capabilities = ClientCapabilities {
                video_codecs: codecs.iter().map(ToString::to_string).collect(),
                hdr,
                ..ClientCapabilities::default()
            };
            let streams = vec![
                source("english", "1080p", "AVC", &[], "English"),
                source("4k hdr", "2160p", "HEVC", &["HDR10"], "German"),
                source("4k", "2160p", "HEVC", &[], "German"),
                source("small", "720p", "AVC", &[], "German"),
                source("anime", "1080p", "AVC", &["10bit"], "German"),
                source("full", "1080p", "AVC", &[], "German"),
            ];
            let screen = Screen {
                capabilities: &capabilities,
                max_height,
            };
            rank(streams, Before::Earlier(None), &["de".into()], screen)
                .into_iter()
                .map(|s| s.info.id)
                .collect()
        };
        assert_eq!(
            order(&["h264"], false, None),
            ["full", "4k hdr", "4k", "small", "anime", "english"]
        );
        assert_eq!(order(&["h264", "hevc"], false, None)[0], "4k");
        assert_eq!(order(&["h264", "hevc"], true, None)[0], "4k hdr");
        assert_eq!(order(&["h264", "hevc"], true, Some(720))[0], "small");
    }

    fn order(group: Option<&str>) -> Vec<String> {
        let streams = vec![
            stream("first", None, None),
            stream("cached", Some("x"), Some(true)),
            stream("group", Some("g"), Some(false)),
            stream("cached2", None, Some(true)),
        ];
        rank(
            streams,
            group.map_or(Before::Earlier(None), Before::Now),
            &[],
            screen(&ClientCapabilities::default()),
        )
        .into_iter()
        .map(|s| s.info.id)
        .collect()
    }

    #[test]
    fn group_wins_over_cached_over_position() {
        assert_eq!(order(Some("g")), ["group", "cached", "cached2", "first"]);
        assert_eq!(order(None), ["cached", "cached2", "first", "group"]);
        assert_eq!(order(Some("gone"))[0], "cached");
    }

    #[test]
    fn language_wins_over_an_earlier_group_and_position() {
        let spoken = |id: &str, group, languages: &[&str]| {
            let mut stream = stream(id, group, Some(true));
            stream.info.languages = languages.iter().map(ToString::to_string).collect();
            stream
        };
        let streams = || {
            vec![
                spoken("untagged", Some("g"), &[]),
                spoken("french", None, &["French"]),
                spoken("multi", None, &["Multi"]),
                spoken("german", None, &["English", "German"]),
            ]
        };
        let order = |before, wanted: &[&str]| -> Vec<String> {
            let wanted: Vec<String> = wanted.iter().map(ToString::to_string).collect();
            let ranked = rank(
                streams(),
                before,
                &wanted,
                screen(&ClientCapabilities::default()),
            );
            ranked.into_iter().map(|s| s.info.id).collect()
        };
        let earlier = Before::Earlier(Some("g"));
        assert_eq!(
            order(earlier, &["de", "en"]),
            ["german", "multi", "untagged", "french"]
        );
        assert_eq!(order(earlier, &["en"])[0], "untagged");
        assert_eq!(order(Before::Now("g"), &["de"])[0], "untagged");
    }
}
