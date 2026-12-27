//! Titles as addons describe them.

use std::collections::HashSet;

use acheron_core::media::{Episode, MediaKind, TitleDetail, TitleSummary, Traits};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde_json::Value;

use super::picture::Picture;
use crate::http::Failure;
use crate::{json, text};

/// AIOStreams reports errors as titles whose id starts like this.
const ERROR_ID: &str = "aiostreamserror";

/// One page of a catalog as sent by the addon.
pub struct Listing {
    pub items: Vec<TitleSummary>,
    /// Entries sent, including unreadable ones: the next page starts after them.
    pub received: usize,
    /// The addon said that nothing follows.
    pub is_last: bool,
}

/// Readable entries of a catalog. Errors only if the addon sent nothing but an error.
pub fn listing(body: &Value, kind: MediaKind) -> Result<Listing, Failure> {
    let metas = body["metas"].as_array().ok_or(Failure::Malformed)?;
    let mut seen = HashSet::new();
    let items: Vec<_> = metas
        .iter()
        .filter_map(|meta| summary(meta, kind))
        .filter(|item| seen.insert(item.id.clone()))
        .collect();
    if items.is_empty()
        && let Some(failure) = metas.iter().find_map(reported_error)
    {
        return Err(failure);
    }
    Ok(Listing {
        items,
        received: metas.len(),
        is_last: body["hasMore"] == false,
    })
}

/// Title data; Cinemeta answers unknown ids with a title that has no name.
pub fn title(body: &Value, kind: MediaKind) -> Result<TitleDetail, Failure> {
    let meta = &body["meta"];
    if let Some(failure) = reported_error(meta) {
        return Err(failure);
    }
    let summary = summary(meta, kind).ok_or(Failure::NotFound)?;
    Ok(TitleDetail {
        episodes: match summary.kind {
            MediaKind::Movie => Vec::new(),
            MediaKind::Series => episodes(json::items(meta, "videos"), imdb_id(meta).as_deref()),
        },
        runtime: runtime(&meta["runtime"]),
        cast: people(meta, &["cast"], "Cast"),
        directors: people(meta, &["director", "directors"], "Directors"),
        writers: people(meta, &["writer", "writers"], "Writers"),
        country: json::text(meta, &["country"]),
        awards: json::text(meta, &["awards"]).filter(|text| !text.eq_ignore_ascii_case("n/a")),
        released_at: json::text(meta, &["released"]).and_then(|day| date(&day)),
        trailer: trailer(meta),
        summary,
    })
}

/// Refused credentials, which AIOStreams hides in a successful answer. One bad entry between good
/// ones is only the word of one of its sources.
pub fn refusal(body: &Value) -> Option<Failure> {
    if json::items(body, "metas")
        .iter()
        .any(|meta| reported_error(meta).is_none())
    {
        return None;
    }
    json::items(body, "metas")
        .iter()
        .chain([&body["meta"]])
        .find_map(reported_error)
        .filter(|failure| *failure == Failure::Unauthorized)
}

fn reported_error(meta: &Value) -> Option<Failure> {
    meta["id"].as_str().filter(|id| id.starts_with(ERROR_ID))?;
    let reason = json::text(meta, &["description", "name"]).unwrap_or_default();
    Some(match reason.as_str() {
        "Invalid password" | "User not found" => Failure::Unauthorized,
        "Rate Limit Exceeded" => Failure::RateLimited,
        _ => Failure::Rejected(text::message(&reason)),
    })
}

fn imdb_id(meta: &Value) -> Option<String> {
    ["id", "imdb_id"]
        .iter()
        .filter_map(|key| json::text(meta, &[key]))
        .find(|id| id.starts_with("tt"))
}

fn summary(meta: &Value, kind: MediaKind) -> Option<TitleSummary> {
    let id = json::text(meta, &["id", "imdb_id"]).filter(|id| !id.starts_with(ERROR_ID))?;
    let imdb_id = imdb_id(meta);
    let picture = |key: &str, picture: Picture| {
        picture.address(&json::text(meta, &[key])?, imdb_id.as_deref())
    };
    Some(TitleSummary {
        id,
        kind: meta["type"]
            .as_str()
            .and_then(MediaKind::parse)
            .unwrap_or(kind),
        name: json::text(meta, &["name", "title"])?,
        poster: picture("poster", Picture::Poster),
        background: picture("background", Picture::Background),
        logo: picture("logo", Picture::Logo),
        description: json::text(meta, &["description", "overview"]),
        year: json::text(meta, &["releaseInfo", "year", "released"])
            .and_then(|years| normalise_years(&years)),
        rating: json::text(meta, &["imdbRating"])
            .and_then(|rating| rating.parse().ok())
            .filter(|rating| *rating > 0.0 && *rating <= 10.0),
        genres: people(meta, &["genres", "genre"], "Genres"),
        traits: Traits {
            cast: people(meta, &["cast"], "Cast"),
            directors: people(meta, &["director", "directors"], "Directors"),
            countries: json::text(meta, &["country"]).map_or_default(|names| {
                names
                    .split(',')
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .collect()
            }),
            minutes: runtime(&meta["runtime"]).and_then(|text| minutes(&text)),
        },
    })
}

/// Names from one of the fields, or from the links that replaced them in newer addons.
fn people(meta: &Value, keys: &[&str], category: &str) -> Vec<String> {
    let names = json::texts(meta, keys);
    if !names.is_empty() {
        return names;
    }
    json::items(meta, "links")
        .iter()
        .filter(|link| {
            link["category"]
                .as_str()
                .is_some_and(|c| c.eq_ignore_ascii_case(category))
        })
        .filter_map(|link| json::text(link, &["name"]))
        .collect()
}

/// `2011–2019` to `2011-2019`, `2019–` to `since 2019`, a date to its year.
fn normalise_years(value: &str) -> Option<String> {
    let compact: String = text::plain_dashes(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if let Some(date) = compact.get(..10)
        && NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
    {
        return Some(date[..4].to_owned());
    }
    match compact.split_once('-') {
        Some(("", "")) => None,
        Some((from, "")) => Some(format!("since {from}")),
        Some(("", to)) => Some(to.to_owned()),
        Some((from, to)) if from == to => Some(from.to_owned()),
        Some(_) => Some(compact),
        // Free text such as "Coming soon" keeps its spaces.
        None => Some(value.to_owned()),
    }
}

fn runtime(value: &Value) -> Option<String> {
    match value {
        Value::Number(minutes) => Some(format!("{minutes} min")),
        Value::String(s) if !s.trim().is_empty() => Some(text::plain_dashes(s.trim())),
        _ => None,
    }
}

/// `119 min` and `1h 59min` as 119.
fn minutes(runtime: &str) -> Option<u16> {
    let mut total = 0;
    let mut number = None;
    for c in runtime.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = Some(
                number
                    .unwrap_or(0_u32)
                    .checked_mul(10)?
                    .checked_add(digit)?,
            );
        } else if let Some(value) = number.filter(|_| c.is_alphabetic()) {
            total += if c == 'h' {
                value.checked_mul(60)?
            } else {
                value
            };
            number = None;
        }
    }
    u16::try_from(total + number.unwrap_or(0))
        .ok()
        .filter(|minutes| *minutes > 0)
}

fn trailer(meta: &Value) -> Option<String> {
    let trailers = json::items(meta, "trailers");
    let is_trailer = |entry: &&Value| entry["type"] == "Trailer";
    json::items(meta, "trailerStreams")
        .iter()
        .chain(trailers.iter().filter(is_trailer))
        .chain(trailers)
        .filter_map(|entry| json::text(entry, &["ytId", "source"]))
        .find(|id| {
            id.len() == 11
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

fn episodes(videos: &[Value], imdb_id: Option<&str>) -> Vec<Episode> {
    let mut seen = HashSet::new();
    let mut episodes: Vec<_> = videos
        .iter()
        .enumerate()
        .filter_map(|(position, video)| episode(video, position, imdb_id))
        .filter(|episode| seen.insert(episode.video_id.clone()))
        .collect();
    episodes.sort_by_key(|e| (e.season == 0, e.season, e.episode));
    episodes
}

fn episode(video: &Value, position: usize, imdb_id: Option<&str>) -> Option<Episode> {
    let number = |keys: &[&str]| json::whole(video, keys).and_then(|n| u32::try_from(n).ok());
    let episode = number(&["episode", "number"]).or_else(|| u32::try_from(position + 1).ok())?;
    let season = number(&["season"]).unwrap_or(1);
    let thumbnail = Picture::Thumbnail { season, episode };
    Some(Episode {
        video_id: json::text(video, &["id"])?,
        season,
        episode,
        name: json::text(video, &["name", "title"]).unwrap_or_else(|| format!("Episode {episode}")),
        overview: json::text(video, &["overview", "description"]),
        thumbnail: json::text(video, &["thumbnail"])
            .and_then(|raw| thumbnail.address(&raw, imdb_id)),
        released_at: json::text(video, &["firstAired", "released"]).and_then(|s| date(&s)),
    })
}

fn date(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|date| date.to_utc())
        .ok()
        .or_else(|| {
            let day = NaiveDate::parse_from_str(value.get(..10)?, "%Y-%m-%d").ok()?;
            Some(day.and_time(NaiveTime::MIN).and_utc())
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn years_are_readable() {
        for (upstream, expected) in [
            ("2011–2019", Some("2011-2019")),
            ("2011 — 2019", Some("2011-2019")),
            ("2019–", Some("since 2019")),
            ("2019-2019", Some("2019")),
            ("2008-04-09T21:00:00.000Z", Some("2008")),
            ("2008", Some("2008")),
            ("Coming soon", Some("Coming soon")),
            ("–", None),
        ] {
            assert_eq!(normalise_years(upstream).as_deref(), expected, "{upstream}");
        }
    }

    #[test]
    fn runtimes_become_minutes() {
        for (text, expected) in [
            ("119 min", Some(119)),
            ("1h 59min", Some(119)),
            ("2h", Some(120)),
            ("24", Some(24)),
            ("unknown", None),
        ] {
            assert_eq!(minutes(text), expected, "{text}");
        }
    }

    #[test]
    fn no_picture_carries_a_key() {
        let keyed = "https://api.ratingposterdb.com/KEY/imdb/poster-default/x.jpg";
        let body = json!({ "meta": {
            "id": "kitsu:1", "imdb_id": "tt7", "name": "X",
            "poster": keyed, "background": keyed, "logo": keyed,
            "videos": [{ "id": "kitsu:1:1", "season": 1, "episode": 1, "thumbnail": keyed }]
        }});
        let detail = title(&body, MediaKind::Series).unwrap();
        let sent = serde_json::to_string(&detail).unwrap();
        assert!(!sent.contains("KEY"), "{sent}");
        assert_eq!(sent.matches("metahub.space").count(), 4, "{sent}");
    }

    #[test]
    fn messy_fields_are_tolerated() {
        let detail = title(
            &json!({ "meta": {
                "id": "kitsu:1", "type": "anime", "name": "X", "director": "One", "cast": null,
                "awards": "N/A", "writer": "Two", "released": "2020-01-02",
                "imdbRating": 7.5, "runtime": 24, "links": [{ "name": "Voice", "category": "Cast" }],
                "videos": [
                    { "title": "no id" },
                    { "id": "kitsu:1:2", "episode": "2", "released": "2020-01-02" },
                    { "id": "kitsu:1:1" , "number": 1, "title": "First" },
                    7
                ]
            }}),
            MediaKind::Series,
        )
        .unwrap();
        assert_eq!(detail.summary.kind, MediaKind::Series);
        assert_eq!(detail.summary.rating, Some(7.5));
        assert_eq!(detail.directors, ["One"]);
        assert_eq!(detail.cast, ["Voice"]);
        assert_eq!((detail.writers, detail.awards), (vec!["Two".into()], None));
        assert!(detail.released_at.is_some());
        assert_eq!(detail.runtime.as_deref(), Some("24 min"));
        let names: Vec<_> = detail.episodes.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["First", "Episode 2"]);
        assert!(detail.episodes[1].released_at.is_some());
    }
}
