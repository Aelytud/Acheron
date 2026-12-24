//! Search results to sources.

use std::collections::BTreeMap;

use acheron_core::stream::{
    ExternalSubtitle, ResolvedStream, StreamInfo, StreamList, StreamLocation, StreamOrigin,
};
use reqwest::header::{HeaderName, HeaderValue};
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use crate::{json, text};

/// Headers that belong to the connection of the player, not to the source.
const CONNECTION_HEADERS: &[&str] = &[
    "host",
    "range",
    "connection",
    "content-length",
    "transfer-encoding",
];

/// Maps the data of a search. `reachable` turns a raw URL into one the server may open.
pub fn stream_list(data: &Value, reachable: impl Fn(&str) -> Option<Url>) -> StreamList {
    let results = json::items(data, "results");
    let streams: Vec<_> = results
        .iter()
        .filter_map(|result| stream(result, &reachable))
        .collect();
    let mut errors: Vec<String> = Vec::new();
    for error in json::items(data, "errors") {
        let parts = [&["title"], &["description"]]
            .into_iter()
            .filter_map(|key| json::text(error, key))
            .collect::<Vec<_>>();
        let message = text::message(&parts.join(": "));
        if !message.is_empty() && !errors.contains(&message) {
            errors.push(message);
        }
    }

    let dropped = results.len() - streams.len();
    if dropped > 0 {
        tracing::debug!(
            dropped,
            kept = streams.len(),
            "sources without playable URL"
        );
    }
    if streams.is_empty() && dropped > 0 {
        errors.push(format!(
            "AIOStreams found sources ({dropped}), but none of them can be played. \
             Check that a debrid or usenet service is set up there."
        ));
    }
    StreamList { streams, errors }
}

fn stream(result: &Value, reachable: &impl Fn(&str) -> Option<Url>) -> Option<ResolvedStream> {
    if matches!(result["type"].as_str(), Some("error" | "statistic")) {
        return None;
    }
    let url = reachable(result["url"].as_str()?)?;
    let file = &result["parsedFile"];
    let mut audio_tags = known(json::texts(file, &["audioTags"]));
    audio_tags.extend(known(json::texts(file, &["audioChannels"])));
    Some(ResolvedStream {
        info: StreamInfo {
            id: Uuid::new_v4().to_string(),
            origin: StreamOrigin::Remote,
            filename: json::text(result, &["filename", "folderName"]),
            resolution: known_one(file, "resolution"),
            quality: known_one(file, "quality"),
            encode: known_one(file, "encode"),
            visual_tags: known(json::texts(file, &["visualTags"])),
            audio_tags,
            languages: known(json::texts(file, &["languages"])),
            size_bytes: size(&result["size"]),
            addon: json::text(result, &["addon"]),
            service: json::text(result, &["service"]),
            cached: result["cached"].as_bool(),
            binge_group: json::text(result, &["bingeGroup"]),
        },
        location: StreamLocation::Remote {
            url,
            headers: headers(&result["requestHeaders"]),
        },
        subtitles: json::items(result, "subtitles")
            .iter()
            .filter_map(|subtitle| {
                Some(ExternalSubtitle {
                    url: reachable(subtitle["url"].as_str()?)?,
                    language: json::text(subtitle, &["lang"])?,
                    label: json::text(subtitle, &["label", "title"]),
                })
            })
            .collect(),
    })
}

/// Sizes estimated from a bitrate are fractions.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn size(value: &Value) -> Option<u64> {
    value
        .as_f64()
        .filter(|bytes| *bytes >= 1.0)
        .map(|bytes| bytes as u64)
}

fn known(values: Vec<String>) -> Vec<String> {
    values.into_iter().filter(|v| v != "Unknown").collect()
}

fn known_one(file: &Value, key: &str) -> Option<String> {
    json::text(file, &[key]).filter(|v| v != "Unknown")
}

/// Only headers that are valid on the wire: a line break would smuggle in further ones.
fn headers(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| {
            let value = value.as_str()?;
            let parsed = HeaderName::try_from(name.as_str()).ok()?;
            HeaderValue::from_str(value).ok()?;
            (!CONNECTION_HEADERS.contains(&parsed.as_str()))
                .then(|| (name.clone(), value.to_owned()))
        })
        .collect()
}
