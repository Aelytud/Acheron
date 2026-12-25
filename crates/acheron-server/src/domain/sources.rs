//! Choice of a remote source.

use acheron_core::language;
use acheron_core::stream::ResolvedStream;

/// The kind of source that was played before.
#[derive(Debug, Clone, Copy)]
pub enum Before<'a> {
    /// In the running player, one episode after the other: goes on the same way.
    Now(&'a str),
    /// Some other day: goes on the same way unless other sources fit the wanted languages better.
    Earlier(Option<&'a str>),
}

/// Most promising first: sources that start at once, then those in the most wanted language, then
/// the order of `AIOStreams`.
pub fn rank(
    mut streams: Vec<ResolvedStream>,
    before: Before<'_>,
    wanted: &[String],
) -> Vec<ResolvedStream> {
    let place = |s: &ResolvedStream| language_place(&s.info.languages, wanted);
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
            let ranked = rank(streams(), before, &wanted);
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
