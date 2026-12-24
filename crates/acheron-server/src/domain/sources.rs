//! Choice of a remote source.

use acheron_core::stream::ResolvedStream;

/// Most promising first: same kind of source as before, then sources that start at once, then
/// the order of AIOStreams.
pub fn rank(mut streams: Vec<ResolvedStream>, binge_group: Option<&str>) -> Vec<ResolvedStream> {
    streams.sort_by_key(|s| {
        let same_group = binge_group.is_some() && s.info.binge_group.as_deref() == binge_group;
        (!same_group, s.info.cached != Some(true))
    });
    streams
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
        rank(streams, group)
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
}
