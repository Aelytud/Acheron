//! Rows for one person.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use acheron_core::media::TitleSummary;
use chrono::{DateTime, Datelike as _, Utc};

use super::features::{Vector, similarity};
use super::pool::{Catalogue, PoolTitle};
use super::taste::{Signal, Taste};
use super::themes::{Facts, THEMES, Theme, first_year};

const ROW_LEN: usize = 20;
/// A row with less looks like a mistake.
const MIN_ROW: usize = 7;
const MAX_BECAUSE: usize = 3;
const MAX_THEMES: usize = 16;
const MAX_PEOPLE: usize = 2;
/// Below this a title has nothing to do with the one it is recommended for.
const MIN_SIMILARITY: f32 = 0.2;
/// A row on the page of a title may be shorter: it is about that title.
const MIN_RELATED: usize = 4;
const MAX_RELATED_PEOPLE: usize = 2;
/// A title of the taste that is so close explains why someone is on the page.
const REMINDS_OF: f32 = 0.3;
/// How much a title loses for resembling its neighbours in the row.
const VARIETY: f32 = 0.28;
const NEIGHBOURS: usize = 5;
/// Titles that start with the same words belong to one series of films.
const MAX_OF_FRANCHISE: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    pub id: String,
    pub title: String,
    /// Why this row is here.
    pub note: Option<String>,
    pub items: Vec<TitleSummary>,
}

pub struct Shelves<'a> {
    pool: &'a Catalogue,
    taste: Taste,
    /// Signals with the vector of their title, the strongest first.
    known: Vec<(&'a Signal, Vector)>,
    /// Watched or refused: never recommended again.
    done: HashSet<&'a str>,
    /// Marked with "Not for me".
    refused: HashSet<&'a str>,
    /// On the watchlist: has a row of its own.
    listed: HashSet<&'a str>,
    /// Score of every title in the pool.
    scores: Vec<f32>,
    affinity: Vec<f32>,
    seed: u64,
    this_year: u16,
}

fn hash(parts: &[&str], seed: u64) -> f32 {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    parts.hash(&mut hasher);
    (hasher.finish() % 10_000) as f32 / 10_000.0
}

impl<'a> Shelves<'a> {
    /// `others` are titles a signal refers to that the pool does not have.
    pub fn new(
        pool: &'a Catalogue,
        signals: &'a [Signal],
        others: &HashMap<String, TitleSummary>,
        user: &str,
        now: DateTime<Utc>,
    ) -> Self {
        let known: Vec<_> = signals
            .iter()
            .filter_map(|signal| {
                let vector = match pool.get(&signal.title_id) {
                    Some(title) => title.vector.clone(),
                    None => pool.vocabulary.vector(others.get(&signal.title_id)?),
                };
                Some((signal, vector))
            })
            .collect();
        let taste = Taste::new(&known);
        // The order changes from day to day, not from click to click.
        let mut hasher = DefaultHasher::new();
        (user, now.num_days_from_ce()).hash(&mut hasher);
        let seed = hasher.finish();
        let affinity: Vec<f32> = pool
            .titles
            .iter()
            .map(|t| taste.affinity(&t.vector))
            .collect();
        let scores = pool
            .titles
            .iter()
            .zip(&affinity)
            .map(|(title, affinity)| {
                let chance = hash(&[&title.summary.id], seed);
                if taste.is_known {
                    affinity + 0.2 * title.quality + 0.1 * title.popularity + 0.07 * chance
                } else {
                    0.5 * title.quality + 0.4 * title.popularity + 0.15 * chance
                }
            })
            .collect();
        Self {
            taste,
            done: signals
                .iter()
                .filter(|s| s.watched || s.weight < 0.0)
                .map(|s| s.title_id.as_str())
                .collect(),
            refused: signals
                .iter()
                .filter(|s| s.weight < 0.0)
                .map(|s| s.title_id.as_str())
                .collect(),
            listed: signals
                .iter()
                .filter(|s| !s.watched && s.weight > 0.0)
                .map(|s| s.title_id.as_str())
                .collect(),
            known,
            pool,
            scores,
            affinity,
            seed,
            this_year: u16::try_from(now.year()).unwrap_or(0),
        }
    }

    /// The rows of the home page, the most personal first. No title appears twice.
    pub fn rows(&self) -> Vec<Shelf> {
        let mut used = HashSet::new();
        let mut because: Vec<Shelf> = Vec::new();
        for (signal, vector) in self.seeds() {
            because.extend(self.keep(self.because(signal, vector), &mut used));
        }
        let mut because = because.into_iter();
        let mut rows: Vec<Shelf> = because.next().into_iter().collect();
        rows.extend(self.keep(self.picks(), &mut used));
        let mut people = self.people().into_iter();
        for (i, theme) in self.themes().into_iter().enumerate() {
            rows.extend(self.keep(self.theme(theme), &mut used));
            if i % 3 == 1 {
                rows.extend(because.next());
            }
            if i % 4 == 2
                && let Some(person) = people.next()
            {
                rows.extend(self.keep(person, &mut used));
            }
        }
        rows.extend(because);
        rows
    }

    /// A single row with up to `len` titles.
    pub fn row(&self, id: &str, len: usize) -> Option<Shelf> {
        let draft = if id == "picks" {
            self.picks()
        } else if let Some(title) = id.strip_prefix("because:") {
            let (signal, vector) = self.known.iter().find(|(s, _)| s.title_id == title)?;
            self.because(signal, vector)
        } else if let Some(title) = id.strip_prefix("like:") {
            self.alike(&self.pool.get(title)?.summary)
        } else if let Some(name) = id.strip_prefix("theme:") {
            self.theme(Theme::find(name)?)
        } else {
            let (role, name) = id.split_once(':')?;
            let person = Person {
                directs: role == "director",
                name,
            };
            let draft = (person.directs || role == "with").then(|| self.person(person))?;
            (!draft.ranked.is_empty()).then_some(draft)?
        };
        Some(self.finish(draft, &HashSet::new(), len))
    }

    /// The rows on the page of a title: the films it belongs to, similar titles, its people, and
    /// what else fits the person. No title appears twice.
    pub fn related(&self, title: &TitleSummary) -> Vec<Shelf> {
        let mut used: HashSet<usize> = self
            .pool
            .index
            .get(&title.id)
            .copied()
            .into_iter()
            .collect();
        let mut rows = Vec::new();
        let family = self.family(title, &used);
        let mut alike = self.alike(title);
        if family.len() >= 2 {
            used.extend(&family);
            rows.push(Shelf {
                id: format!("family:{}", title.id),
                title: "From the same franchise".into(),
                note: None,
                items: family
                    .iter()
                    .map(|i| poster(&self.pool.titles[*i]))
                    .collect(),
            });
        } else if let Some(only) = family.first() {
            // Too little for a row of its own.
            alike.ranked.retain(|(i, _)| i != only);
            alike.ranked.insert(0, (*only, f32::MAX));
        }
        let mut add = |rows: &mut Vec<Shelf>, draft: Draft| {
            let shelf = self.finish(draft, &used, ROW_LEN);
            if shelf.items.len() >= MIN_RELATED {
                let places = shelf
                    .items
                    .iter()
                    .filter_map(|t| self.pool.index.get(&t.id));
                used.extend(places);
                rows.push(shelf);
                return true;
            }
            false
        };
        // The year alone makes nothing similar.
        if !title.genres.is_empty() || title.description.is_some() {
            add(&mut rows, alike);
        }
        let mut people = 0;
        for person in people_of(title) {
            if people < MAX_RELATED_PEOPLE && add(&mut rows, self.person(person)) {
                people += 1;
            }
        }
        let vector = self.pool.vocabulary.vector(title);
        let reminder = self
            .known
            .iter()
            .filter(|(s, _)| s.weight >= 0.3 && (s.watched || s.liked) && s.title_id != title.id)
            .map(|(s, v)| (s, v, similarity(v, &vector)))
            .filter(|(.., close)| *close >= REMINDS_OF)
            .max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((signal, vector, _)) = reminder {
            add(&mut rows, self.because(signal, vector));
        }
        if rows.len() < 2 {
            add(&mut rows, self.picks());
        }
        rows
    }

    /// Other parts of a series of films, the oldest first, also those already watched.
    fn family(&self, title: &TitleSummary, used: &HashSet<usize>) -> Vec<usize> {
        let name = franchise(&title.name);
        let mut found: Vec<usize> = self
            .pool
            .titles
            .iter()
            .enumerate()
            .filter(|(i, t)| !used.contains(i) && self.is_shown(t))
            .filter(|(_, t)| !name.is_empty() && franchise(&t.summary.name) == name)
            .map(|(i, _)| i)
            .collect();
        found.sort_by_key(|i| first_year(&self.pool.titles[*i].summary));
        found
    }

    fn alike(&self, title: &TitleSummary) -> Draft {
        let vector = self.pool.vocabulary.vector(title);
        Draft {
            id: format!("like:{}", title.id),
            title: "More like this".into(),
            note: None,
            ranked: self.rank(|i, t| {
                let close = similarity(&vector, &t.vector);
                (close >= MIN_SIMILARITY && t.summary.id != title.id).then(|| {
                    let kind = if t.summary.kind == title.kind {
                        0.08
                    } else {
                        0.0
                    };
                    close + 0.12 * self.affinity[i] + 0.15 * t.quality + 0.05 * t.popularity + kind
                })
            }),
        }
    }

    /// Everything of a person, also what was already watched.
    fn person(&self, person: Person<'_>) -> Draft {
        let mut ranked: Vec<_> = self
            .pool
            .titles
            .iter()
            .enumerate()
            .filter(|(_, t)| self.is_shown(t) && person.is_in(&t.summary))
            .map(|(i, _)| (i, self.scores[i]))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let Person { directs, name } = person;
        Draft {
            id: format!("{}:{name}", if directs { "director" } else { "with" }),
            title: format!("{} {name}", if directs { "Directed by" } else { "With" }),
            note: None,
            ranked,
        }
    }

    fn is_shown(&self, title: &PoolTitle) -> bool {
        title.summary.poster.is_some() && !self.refused.contains(title.summary.id.as_str())
    }

    /// The titles that fit best, for the banner.
    pub fn best(&self, len: usize) -> Vec<TitleSummary> {
        if !self.taste.is_known {
            return Vec::new();
        }
        let shown = |t: &TitleSummary| {
            t.background.is_some() && t.description.as_ref().is_some_and(|d| !d.is_empty())
        };
        let mut draft = self.picks();
        draft
            .ranked
            .retain(|(i, _)| shown(&self.pool.titles[*i].summary));
        self.mix(&draft.ranked, &HashSet::new(), len)
            .into_iter()
            .map(|i| self.pool.titles[i].summary.clone())
            .collect()
    }

    fn keep(&self, draft: Draft, used: &mut HashSet<usize>) -> Option<Shelf> {
        let shelf = self.finish(draft, used, ROW_LEN);
        if shelf.items.len() < MIN_ROW {
            return None;
        }
        used.extend(
            shelf
                .items
                .iter()
                .filter_map(|t| self.pool.index.get(&t.id)),
        );
        Some(shelf)
    }

    fn finish(&self, draft: Draft, used: &HashSet<usize>, len: usize) -> Shelf {
        Shelf {
            items: self
                .mix(&draft.ranked, used, len)
                .into_iter()
                .map(|i| poster(&self.pool.titles[i]))
                .collect(),
            id: draft.id,
            title: draft.title,
            note: draft.note,
        }
    }

    /// Scores what `score` accepts of the titles that may be recommended, the best first.
    fn rank(&self, score: impl Fn(usize, &PoolTitle) -> Option<f32>) -> Vec<(usize, f32)> {
        let mut ranked: Vec<_> = self
            .pool
            .titles
            .iter()
            .enumerate()
            .filter(|(_, t)| !self.done.contains(t.summary.id.as_str()))
            .filter(|(_, t)| t.summary.poster.is_some())
            .filter_map(|(i, t)| Some((i, score(i, t)?)))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked
    }

    /// Takes the best titles in turn, each time preferring one unlike the last few.
    fn mix(&self, ranked: &[(usize, f32)], used: &HashSet<usize>, len: usize) -> Vec<usize> {
        let mut open: Vec<_> = ranked
            .iter()
            .filter(|(i, _)| !used.contains(i))
            .take(len * 4)
            .copied()
            .collect();
        let mut chosen: Vec<usize> = Vec::with_capacity(len);
        let mut franchises: HashMap<String, usize> = HashMap::new();
        while chosen.len() < len && !open.is_empty() {
            let neighbours = &chosen[chosen.len().saturating_sub(NEIGHBOURS)..];
            let best = open
                .iter()
                .enumerate()
                .map(|(at, (i, score))| {
                    let alike = neighbours
                        .iter()
                        .map(|n| {
                            similarity(&self.pool.titles[*n].vector, &self.pool.titles[*i].vector)
                        })
                        .fold(0.0, f32::max);
                    (at, score - VARIETY * alike)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
            let Some((at, _)) = best else { break };
            let (i, _) = open.remove(at);
            let count = franchises
                .entry(franchise(&self.pool.titles[i].summary.name))
                .or_default();
            if *count < MAX_OF_FRANCHISE {
                *count += 1;
                chosen.push(i);
            }
        }
        chosen
    }

    /// Titles for "Because you watched", each from another corner of the taste.
    fn seeds(&self) -> Vec<(&'a Signal, &Vector)> {
        let mut seeds: Vec<(&'a Signal, &Vector)> = Vec::new();
        let mut candidates: Vec<_> = self
            .known
            .iter()
            .filter(|(s, _)| {
                (s.watched || s.liked) && s.weight >= 0.3 && !self.name_of(s).is_empty()
            })
            .collect();
        // Among the strong ones the row changes daily.
        candidates.sort_by(|a, b| {
            let value = |s: &Signal| s.weight + 0.35 * hash(&[&s.title_id, "seed"], self.seed);
            value(b.0).total_cmp(&value(a.0))
        });
        for (signal, vector) in candidates {
            if seeds.iter().all(|(_, v)| similarity(v, vector) < 0.45) {
                seeds.push((signal, vector));
            }
            if seeds.len() == MAX_BECAUSE {
                break;
            }
        }
        seeds
    }

    /// An opinion alone does not know the name of its title.
    fn name_of(&self, signal: &'a Signal) -> &'a str {
        if signal.name.is_empty() {
            let title = self.pool.get(&signal.title_id);
            title.map_or("", |t| t.summary.name.as_str())
        } else {
            &signal.name
        }
    }

    fn because(&self, signal: &'a Signal, vector: &Vector) -> Draft {
        Draft {
            id: format!("because:{}", signal.title_id),
            title: format!(
                "Because you {} {}",
                if signal.liked { "liked" } else { "watched" },
                self.name_of(signal)
            ),
            note: None,
            ranked: self.rank(|i, t| {
                let close = similarity(vector, &t.vector);
                (close >= MIN_SIMILARITY).then(|| {
                    close + 0.25 * self.affinity[i] + 0.15 * t.quality + 0.05 * t.popularity
                })
            }),
        }
    }

    fn picks(&self) -> Draft {
        let names: Vec<&str> = self
            .known
            .iter()
            .filter(|(s, _)| s.weight >= 0.3 && !s.name.is_empty())
            .map(|(s, _)| s.name.as_str())
            .take(3)
            .collect();
        let note = match names.as_slice() {
            [] => None,
            [one] => Some(format!("From {one}")),
            [rest @ .., last] => Some(format!("From {} and {last}", rest.join(", "))),
        };
        Draft {
            id: "picks".into(),
            title: if self.taste.is_known {
                "Picked for you"
            } else {
                "A good start"
            }
            .into(),
            note,
            ranked: self.rank(|i, t| {
                (!self.listed.contains(t.summary.id.as_str())).then(|| self.scores[i])
            }),
        }
    }

    fn theme(&self, theme: &Theme) -> Draft {
        Draft {
            id: format!("theme:{}", theme.id),
            title: theme.title.into(),
            note: None,
            ranked: self.rank(|i, t| {
                let fit = theme.fit(&self.facts(t))?;
                Some(self.scores[i] + 0.35 * fit + 0.1 * t.quality)
            }),
        }
    }

    fn facts<'t>(&self, title: &'t PoolTitle) -> Facts<'t> {
        Facts {
            title: &title.summary,
            ideas: &title.ideas,
            quality: title.quality,
            popularity: title.popularity,
            this_year: self.this_year,
        }
    }

    /// Themes by how much their best titles are to the taste. Every fourth place goes to a theme
    /// from further away, so that a taste can grow.
    fn themes(&self) -> Vec<&'static Theme> {
        let mut ranked: Vec<(f32, &'static Theme)> = THEMES
            .iter()
            .enumerate()
            .filter_map(|(place, theme)| {
                let mut scores: Vec<f32> = self
                    .pool
                    .titles
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| theme.fit(&self.facts(t)).is_some())
                    .map(|(i, _)| self.scores[i])
                    .collect();
                if scores.len() < MIN_ROW {
                    return None;
                }
                scores.sort_by(|a, b| b.total_cmp(a));
                scores.truncate(12);
                let mean = scores.iter().sum::<f32>() / scores.len() as f32;
                let order = 1.0 - place as f32 / THEMES.len() as f32;
                let chance = hash(&[theme.id, "theme"], self.seed);
                let order = if self.taste.is_known { 0.04 } else { 0.35 } * order;
                Some((mean + order + 0.08 * chance, theme))
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let far = ranked.split_off(ranked.len().min(MAX_THEMES * 3 / 4));
        let mut far: Vec<_> = far
            .into_iter()
            .map(|(_, theme)| (hash(&[theme.id, "far"], self.seed), theme))
            .collect();
        far.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut far = far.into_iter();
        let mut themes = Vec::new();
        for (i, (_, theme)) in ranked.into_iter().enumerate() {
            themes.push(theme);
            if i % 3 == 2 {
                themes.extend(far.next().map(|(_, theme)| theme));
            }
        }
        themes
    }

    /// People who appear in several titles someone liked.
    fn people(&self) -> Vec<Draft> {
        let mut liked: HashMap<(bool, &str), (f32, usize)> = HashMap::new();
        for (signal, _) in self.known.iter().filter(|(s, _)| s.weight > 0.2) {
            let Some(title) = self.pool.get(&signal.title_id) else {
                continue;
            };
            let traits = &title.summary.traits;
            let directors = traits.directors.iter().map(|n| (true, n.as_str()));
            let cast = traits.cast.iter().take(4).map(|n| (false, n.as_str()));
            for person in directors.chain(cast) {
                let entry = liked.entry(person).or_default();
                entry.0 += signal.weight;
                entry.1 += 1;
            }
        }
        let mut people: Vec<_> = liked
            .into_iter()
            .filter(|(_, (_, count))| *count >= 2)
            .collect();
        people.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.0.cmp(&b.0)));
        people
            .into_iter()
            .map(|((directs, name), _)| {
                let mut draft = self.person(Person { directs, name });
                // On the home page only what is still new.
                draft.ranked.retain(|(i, _)| {
                    let id = self.pool.titles[*i].summary.id.as_str();
                    !self.done.contains(id)
                });
                draft
            })
            .filter(|draft| draft.ranked.len() >= MIN_ROW)
            .take(MAX_PEOPLE)
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Person<'t> {
    directs: bool,
    name: &'t str,
}

impl Person<'_> {
    fn is_in(self, title: &TitleSummary) -> bool {
        let names = if self.directs {
            &title.traits.directors
        } else {
            &title.traits.cast
        };
        names.iter().any(|name| name == self.name)
    }
}

/// Who a title is known for, directors first.
fn people_of(title: &TitleSummary) -> impl Iterator<Item = Person<'_>> {
    let directors = title.traits.directors.iter().take(2).map(|name| Person {
        directs: true,
        name,
    });
    let cast = title.traits.cast.iter().take(4).map(|name| Person {
        directs: false,
        name,
    });
    directors.chain(cast)
}

/// A row before the titles are chosen.
struct Draft {
    id: String,
    title: String,
    note: Option<String>,
    ranked: Vec<(usize, f32)>,
}

/// What a poster needs; the texts of hundreds of titles would only slow the page down.
fn poster(title: &PoolTitle) -> TitleSummary {
    TitleSummary {
        background: None,
        logo: None,
        description: None,
        ..title.summary.clone()
    }
}

/// `The Lord of the Rings: The Two Towers` and `Iron Man 2` without what differs.
fn franchise(name: &str) -> String {
    let base = name.split([':', '(']).next().unwrap_or(name).to_lowercase();
    base.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace())
        .to_owned()
}

#[cfg(test)]
mod tests {
    use acheron_core::media::{MediaKind, Traits};

    use super::*;

    fn title(id: &str, genres: &[&str], description: &str, country: &str) -> TitleSummary {
        TitleSummary {
            id: id.into(),
            kind: MediaKind::Movie,
            name: format!("Title {id} of all"),
            poster: Some("p".into()),
            background: Some("b".into()),
            logo: None,
            description: Some(description.into()),
            year: Some("2015".into()),
            rating: Some(7.0),
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            traits: Traits {
                countries: vec![country.into()],
                minutes: Some(110),
                ..Traits::default()
            },
        }
    }

    fn pool() -> Catalogue {
        let mut found = HashMap::new();
        for i in 0..30 {
            for (id, genres, text, country) in [
                (
                    "space",
                    &["Sci-Fi", "Adventure"][..],
                    "An astronaut in space meets a robot.",
                    "United States",
                ),
                (
                    "love",
                    &["Romance", "Comedy"],
                    "Two people fall in love at a wedding.",
                    "France",
                ),
                (
                    "anime",
                    &["Animation", "Action"],
                    "A student fights a demon with magic.",
                    "Japan",
                ),
                (
                    "crime",
                    &["Crime", "Drama"],
                    "A detective investigates a murder.",
                    "United States",
                ),
            ] {
                let id = format!("{id}{i}");
                found.insert(id.clone(), (title(&id, genres, text, country), 0.5));
            }
        }
        Catalogue::new(found)
    }

    fn signal(id: &str, weight: f32) -> Signal {
        Signal {
            title_id: id.into(),
            kind: MediaKind::Movie,
            name: format!("Name {id}"),
            weight,
            watched: true,
            liked: false,
            at: DateTime::UNIX_EPOCH,
        }
    }

    fn shelves<'a>(pool: &'a Catalogue, signals: &'a [Signal]) -> Shelves<'a> {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        Shelves::new(pool, signals, &HashMap::new(), "anna", now)
    }

    #[test]
    fn rows_follow_what_was_watched_and_leave_it_out() {
        let pool = pool();
        let signals = [signal("space1", 1.0), signal("anime1", 0.9)];
        let rows = shelves(&pool, &signals).rows();
        assert!(rows[0].id.starts_with("because:"));
        let starts = rows[0]
            .id
            .trim_start_matches("because:")
            .trim_end_matches('1');
        assert!(rows[0].items.iter().all(|t| t.id.starts_with(starts)));
        let picks = rows.iter().find(|r| r.id == "picks").unwrap();
        assert_eq!(
            picks.note.as_deref(),
            Some("From Name space1 and Name anime1")
        );
        let best: Vec<_> = picks.items.iter().take(6).map(|t| t.id.as_str()).collect();
        assert!(
            best.iter()
                .all(|id| id.starts_with("space") || id.starts_with("anime")),
            "{best:?}"
        );
        let all: Vec<_> = rows.iter().flat_map(|r| &r.items).map(|t| &t.id).collect();
        let unique: HashSet<_> = all.iter().collect();
        assert_eq!(all.len(), unique.len());
        assert!(!all.iter().any(|id| *id == "space1" || *id == "anime1"));
    }

    #[test]
    fn a_refused_title_pushes_its_kind_down() {
        let pool = pool();
        let signals = [signal("crime1", 1.0), signal("love1", -1.0)];
        let shelves = shelves(&pool, &signals);
        let score = |id: &str| shelves.scores[pool.index[id]];
        assert!(score("crime2") > score("space2"));
        assert!(score("space2") > score("love2"));
    }

    #[test]
    fn a_new_person_gets_themes() {
        let pool = pool();
        let rows = shelves(&pool, &[]).rows();
        assert_eq!(rows[0].title, "A good start");
        assert!(rows.iter().any(|r| r.id == "theme:anime"));
        assert!(rows.iter().any(|r| r.id == "theme:futuristic"));
        let anime = shelves(&pool, &[]).row("theme:anime", 100).unwrap();
        assert_eq!(anime.items.len(), 30);
        assert!(shelves(&pool, &[]).row("theme:unknown", 10).is_none());
    }

    #[test]
    fn a_title_leads_to_its_series_similar_ones_and_its_people() {
        let mut found: HashMap<_, _> = pool()
            .titles
            .into_iter()
            .map(|t| (t.summary.id.clone(), (t.summary, t.popularity)))
            .collect();
        let film = |id: &str, name: &str, year: &str| {
            let mut film = title(id, &["Sci-Fi"], "An astronaut in space.", "France");
            film.name = name.into();
            film.year = Some(year.into());
            film.traits.directors = vec!["Ada".into()];
            film
        };
        for n in 0..5 {
            let id = format!("ada{n}");
            found.insert(id.clone(), (film(&id, &format!("Alone {n}x"), "2001"), 0.4));
        }
        for (id, name, year) in [("p3", "Orbit 3", "2020"), ("p2", "Orbit: Two", "2010")] {
            found.insert(id.into(), (film(id, name, year), 0.4));
        }
        let pool = Catalogue::new(found);
        let signals = [signal("space1", 1.0)];
        let shelves = shelves(&pool, &signals);
        // The title itself does not have to be in the pool.
        let page = film("p1", "Orbit", "2000");
        let rows = shelves.related(&page);
        let ids: Vec<_> = rows[0].items.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["p2", "p3"]);
        assert_eq!(rows[1].title, "More like this");
        assert!(!rows[1].items.iter().any(|t| t.id == "space1"));
        let all: Vec<_> = rows.iter().flat_map(|r| &r.items).map(|t| &t.id).collect();
        assert_eq!(all.len(), all.iter().collect::<HashSet<_>>().len());

        let ada = shelves.row("director:Ada", 50).unwrap();
        assert_eq!(
            (ada.title.as_str(), ada.items.len()),
            ("Directed by Ada", 7)
        );
        assert!(shelves.row("director:Nobody", 50).is_none());
        assert!(shelves.row("like:space3", 50).unwrap().items.len() > 5);

        // Nothing is known about it: something the person may like instead.
        let mut unknown = title("local:1", &[], "", "");
        unknown.description = None;
        unknown.traits = Traits::default();
        let rows = shelves.related(&unknown);
        let ids: Vec<_> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["picks"]);
    }

    #[test]
    fn parts_of_a_series_of_films_share_a_name() {
        assert_eq!(franchise("Iron Man 2"), franchise("Iron Man"));
        assert_eq!(franchise("Dune: Part Two"), "dune");
    }
}
