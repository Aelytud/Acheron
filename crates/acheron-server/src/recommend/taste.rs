//! What a person likes, read from what they did.

use std::collections::{HashMap, HashSet};

use acheron_core::media::MediaKind;
use acheron_core::user::{Opinion, Progress, WatchlistEntry};
use chrono::{DateTime, Utc};

use super::features::{Vector, centre, similarity};

/// After this time something counts half.
const HALF_LIFE_DAYS: f64 = 75.0;
/// Old favourites are still favourites.
const MIN_RECENCY: f64 = 0.2;
/// Unfinished and untouched for longer: it was given up, not interrupted.
const GIVEN_UP_DAYS: f64 = 14.0;
/// Titles closer than this belong to the same interest.
const SAME_INTEREST: f32 = 0.42;
const MAX_INTERESTS: usize = 6;

/// What one title says about a person, -1 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    pub title_id: String,
    pub kind: MediaKind,
    pub name: String,
    pub weight: f32,
    /// Seen or started, not only put on the list.
    pub watched: bool,
    /// Said with "Like".
    pub liked: bool,
    pub at: DateTime<Utc>,
}

/// One signal per title, the strongest first.
///
/// `history` holds every entry; `visible` the titles that were not taken out of "Continue
/// watching".
pub fn signals(
    history: &[Progress],
    visible: &HashSet<String>,
    watchlist: &[WatchlistEntry],
    opinions: &[Opinion],
    now: DateTime<Utc>,
) -> Vec<Signal> {
    let mut titles: HashMap<&str, Vec<&Progress>> = HashMap::new();
    for entry in history {
        titles.entry(&entry.title_id).or_default().push(entry);
    }
    let mut signals: HashMap<String, Signal> = HashMap::new();
    for (id, entries) in titles {
        let Some(last) = entries.iter().max_by_key(|p| p.updated_at) else {
            continue;
        };
        let days = days_since(last.updated_at, now);
        let mut weight = match last.kind {
            MediaKind::Movie => film(last, days),
            MediaKind::Series => series(&entries, days),
        };
        // Someone cleaned it away unfinished.
        if !visible.contains(id) && !last.watched {
            weight = weight.min(-0.25);
        }
        signals.insert(
            id.to_owned(),
            Signal {
                title_id: id.to_owned(),
                kind: last.kind,
                name: last.name.clone(),
                weight: narrow(weight * recency(days)),
                watched: true,
                liked: false,
                at: last.updated_at,
            },
        );
    }
    for entry in watchlist {
        signals
            .entry(entry.title.id.clone())
            .or_insert_with(|| Signal {
                title_id: entry.title.id.clone(),
                kind: entry.title.kind,
                name: entry.title.name.clone(),
                weight: narrow(0.45 * recency(days_since(entry.added_at, now))),
                watched: false,
                liked: false,
                at: entry.added_at,
            });
    }
    for opinion in opinions {
        // Said is said: it counts more than what was watched, and does not fade as quickly.
        let weight = if opinion.liked { 1.0 } else { -1.0 }
            * recency(days_since(opinion.updated_at, now) / 3.0);
        let signal = signals
            .entry(opinion.title_id.clone())
            .or_insert_with(|| Signal {
                title_id: opinion.title_id.clone(),
                kind: opinion.kind,
                name: String::new(),
                weight: 0.0,
                watched: false,
                liked: false,
                at: opinion.updated_at,
            });
        signal.weight = narrow(weight);
        signal.liked = opinion.liked;
    }
    let mut signals: Vec<_> = signals.into_values().collect();
    signals.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then_with(|| a.title_id.cmp(&b.title_id))
    });
    signals
}

fn days_since(at: DateTime<Utc>, now: DateTime<Utc>) -> f64 {
    ((now - at).num_minutes().max(0) as f64) / (24.0 * 60.0)
}

fn recency(days: f64) -> f64 {
    0.5_f64.powf(days / HALF_LIFE_DAYS).max(MIN_RECENCY)
}

fn share(p: &Progress) -> f64 {
    if p.watched {
        1.0
    } else if p.duration_secs > 0.0 {
        (p.position_secs / p.duration_secs).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn film(p: &Progress, days: f64) -> f64 {
    let share = share(p);
    if share < 0.6 && days > GIVEN_UP_DAYS {
        // The earlier someone stopped, the clearer.
        return -0.5 * (1.0 - share / 0.6);
    }
    if share < 0.05 { 0.0 } else { 0.3 + 0.7 * share }
}

fn series(entries: &[&Progress], days: f64) -> f64 {
    let seen: f64 = entries.iter().map(|p| share(p)).sum();
    if seen < 1.5 && days > GIVEN_UP_DAYS {
        return -0.35;
    }
    // Ten episodes say much more than one, a hundred hardly more than thirty.
    0.25 + 0.75 * (1.0 - (-seen / 6.0).exp())
}

/// A group of similar titles a person likes.
pub struct Interest {
    pub centre: Vector,
    /// 0 to 1, the strongest interest has 1.
    pub weight: f32,
    /// Position in the signals of the title that stands for it.
    members: Vec<usize>,
}

pub struct Taste {
    pub interests: Vec<Interest>,
    /// Everything together.
    whole: Vector,
    /// What was given up or refused.
    dislikes: Vec<(Vector, f32)>,
    pub is_known: bool,
}

impl Taste {
    /// `known` are the signals with the vector of their title.
    pub fn new(known: &[(&Signal, Vector)]) -> Self {
        let mut interests: Vec<Interest> = Vec::new();
        for (i, (signal, vector)) in known.iter().enumerate() {
            if signal.weight <= 0.05 || vector.is_empty() {
                continue;
            }
            let nearest = interests
                .iter_mut()
                .map(|interest| (similarity(&interest.centre, vector), interest))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((close, interest)) = nearest
                && close >= SAME_INTEREST
            {
                interest.members.push(i);
                interest.weight += signal.weight;
                interest.centre = centre(
                    interest
                        .members
                        .iter()
                        .map(|m| (&known[*m].1, known[*m].0.weight)),
                );
            } else {
                interests.push(Interest {
                    centre: vector.clone(),
                    weight: signal.weight,
                    members: vec![i],
                });
            }
        }
        interests.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        interests.truncate(MAX_INTERESTS);
        // The root keeps a small interest visible next to a big one.
        let most = interests.first().map_or(1.0, |i| i.weight);
        for interest in &mut interests {
            interest.weight = (interest.weight / most).sqrt();
        }
        let liked = known.iter().filter(|(s, _)| s.weight > 0.0);
        Self {
            whole: centre(liked.map(|(s, v)| (v, s.weight))),
            dislikes: known
                .iter()
                .filter(|(s, _)| s.weight < -0.05)
                .map(|(s, v)| (v.clone(), -s.weight))
                .collect(),
            is_known: !interests.is_empty(),
            interests,
        }
    }

    /// How much a title is to this taste, about 0 to 1.
    pub fn affinity(&self, title: &Vector) -> f32 {
        let closest = self
            .interests
            .iter()
            .map(|i| similarity(&i.centre, title) * (0.55 + 0.45 * i.weight))
            .fold(0.0, f32::max);
        let dislike = self
            .dislikes
            .iter()
            .map(|(v, weight)| {
                // Only close relatives: refusing one comedy is not refusing comedy.
                ((similarity(v, title) - 0.35).max(0.0) / 0.65) * weight
            })
            .fold(0.0, f32::max);
        0.75 * closest + 0.25 * similarity(&self.whole, title) - 0.6 * dislike
    }
}

/// Weights are small numbers, their last digits do not matter.
#[allow(clippy::cast_possible_truncation)]
fn narrow(weight: f64) -> f32 {
    weight as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, video: &str, share: f64, days: i64) -> Progress {
        Progress {
            title_id: title.into(),
            kind: if title == video {
                MediaKind::Movie
            } else {
                MediaKind::Series
            },
            video_id: video.into(),
            season: None,
            episode: None,
            name: title.into(),
            episode_name: None,
            poster: None,
            background: None,
            position_secs: share * 1000.0,
            duration_secs: 1000.0,
            watched: share > 0.92,
            binge_group: None,
            updated_at: now() - chrono::TimeDelta::days(days),
        }
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn weights(history: &[Progress], opinions: &[Opinion]) -> HashMap<String, f32> {
        let visible = history.iter().map(|p| p.title_id.clone()).collect();
        signals(history, &visible, &[], opinions, now())
            .into_iter()
            .map(|s| (s.title_id, s.weight))
            .collect()
    }

    #[test]
    fn finished_counts_more_than_started_and_given_up_counts_against() {
        let found = weights(
            &[
                entry("done", "done", 1.0, 1),
                entry("halfway", "halfway", 0.5, 1),
                entry("left", "left", 0.1, 40),
                entry("old", "old", 1.0, 300),
            ],
            &[],
        );
        assert!(found["done"] > found["halfway"] && found["halfway"] > 0.0);
        assert!(found["left"] < 0.0);
        assert!(found["old"] > 0.0 && found["old"] < found["halfway"]);
    }

    #[test]
    fn many_episodes_count_more_than_one() {
        let mut history = vec![entry("one", "one:1:1", 1.0, 1)];
        history.extend((1..20).map(|e| entry("many", &format!("many:1:{e}"), 1.0, 1)));
        let found = weights(&history, &[]);
        assert!(found["many"] > found["one"] + 0.3);
    }

    #[test]
    fn an_opinion_wins_over_what_was_watched() {
        let opinion = Opinion {
            title_id: "done".into(),
            kind: MediaKind::Movie,
            liked: false,
            updated_at: now(),
        };
        assert!(weights(&[entry("done", "done", 1.0, 1)], &[opinion])["done"] < -0.9);
    }
}
