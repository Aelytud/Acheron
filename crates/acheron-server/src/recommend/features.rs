//! Titles as vectors.

use std::collections::{HashMap, HashSet};

use acheron_core::media::{MediaKind, TitleSummary};

use super::themes::{IDEAS, first_year, is_anime};

/// Sorted by feature, length 1, or less if little is known about the title.
pub type Vector = Vec<(u32, f32)>;

/// Groups of features and how much each says about a title. Every group is brought to length 1
/// first, so that a long description does not count more than two genres.
const GROUPS: usize = 9;
const WEIGHTS: [f32; GROUPS] = [
    1.0,  // genres
    0.55, // pairs of genres: horror comedy is neither
    1.15, // ideas
    0.45, // words
    0.8,  // directors
    0.6,  // cast
    0.35, // origin
    0.3,  // era
    0.2,  // form: film, series, short, long
];
/// Length of a vector with a genre and something more.
const KNOWN_ENOUGH: f32 = 1.2;
const ANIME_WEIGHT: f32 = 3.0;
/// The first names of the cast carry the title.
const MAX_CAST: usize = 5;
const MAX_WORDS: usize = 14;
/// Words in fewer titles are names, words in more are filler.
const MIN_WORD_TITLES: u32 = 4;
const MAX_WORD_SHARE: f32 = 0.04;

/// The features of the pool and how rare each is.
#[derive(Default)]
pub struct Vocabulary {
    ids: HashMap<(u8, String), u32>,
    rarity: Vec<f32>,
}

/// Raw features of a title: group, name, strength.
fn raw(title: &TitleSummary) -> Vec<(u8, String, f32)> {
    let mut found = Vec::new();
    let mut genres: Vec<String> = title.genres.iter().map(|g| genre(g)).collect();
    genres.sort_unstable();
    genres.dedup();
    for (i, a) in genres.iter().enumerate() {
        found.push((0, a.clone(), 1.0));
        for b in &genres[i + 1..] {
            found.push((1, format!("{a}+{b}"), 1.0));
        }
    }
    for idea in ideas(title) {
        found.push((2, IDEAS[idea].0.to_owned(), 1.0));
    }
    for word in words(title.description.as_deref().unwrap_or_default()) {
        found.push((3, word, 1.0));
    }
    for name in &title.traits.directors {
        found.push((4, name.to_lowercase(), 1.0));
    }
    for (i, name) in title.traits.cast.iter().take(MAX_CAST).enumerate() {
        found.push((5, name.to_lowercase(), 1.0 / (1.0 + i as f32 * 0.3)));
    }
    if is_anime(title) {
        found.push((6, "anime".to_owned(), ANIME_WEIGHT));
    }
    if let Some(country) = title.traits.countries.first() {
        found.push((6, country.to_lowercase(), 1.0));
    }
    if let Some(year) = first_year(title) {
        // Neighbouring decades are close to each other.
        let decade = year / 10;
        found.push((7, decade.to_string(), 1.0));
        let next = if year % 10 < 5 {
            decade - 1
        } else {
            decade + 1
        };
        found.push((7, next.to_string(), 0.5));
    }
    found.push((8, title.kind.as_str().to_owned(), 1.0));
    if title.kind == MediaKind::Movie
        && let Some(minutes) = title.traits.minutes
    {
        let length = match minutes {
            ..=99 => "short",
            100..=139 => "usual",
            _ => "long",
        };
        found.push((8, length.to_owned(), 0.6));
    }
    found
}

/// Addons spell the same genre differently.
fn genre(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "sci-fi" | "science fiction" | "scifi" | "sci-fi & fantasy" => "sci-fi".into(),
        "sport" | "sports" => "sport".into(),
        "action & adventure" => "action".into(),
        "war & politics" => "war".into(),
        "kids" | "children" | "family" => "family".into(),
        "suspense" | "thriller" => "thriller".into(),
        other => other.to_owned(),
    }
}

/// Indices into [`IDEAS`] of what name and description talk about.
pub fn ideas(title: &TitleSummary) -> Vec<usize> {
    let mut text = String::from(" ");
    for part in [Some(title.name.as_str()), title.description.as_deref()] {
        for c in part.unwrap_or_default().chars() {
            text.extend(
                if c.is_alphanumeric() || c == '-' {
                    c
                } else {
                    ' '
                }
                .to_lowercase(),
            );
        }
        text.push(' ');
    }
    let text = text
        .split_whitespace()
        .fold(String::from(" "), |mut all, word| {
            all.push_str(word);
            all.push(' ');
            all
        });
    IDEAS
        .iter()
        .enumerate()
        .filter(|(_, (_, starts))| {
            starts.iter().any(|start| {
                text.match_indices(start)
                    .any(|(at, _)| text.as_bytes()[at - 1] == b' ')
            })
        })
        .map(|(i, _)| i)
        .collect()
}

const FILLER: &[&str] = &[
    "about",
    "after",
    "again",
    "against",
    "along",
    "also",
    "another",
    "around",
    "away",
    "back",
    "become",
    "becomes",
    "before",
    "begins",
    "being",
    "between",
    "beyond",
    "both",
    "bring",
    "brings",
    "called",
    "comes",
    "could",
    "different",
    "discover",
    "discovers",
    "each",
    "every",
    "everything",
    "face",
    "faces",
    "film",
    "find",
    "finds",
    "first",
    "follows",
    "forced",
    "from",
    "gets",
    "group",
    "have",
    "having",
    "help",
    "herself",
    "himself",
    "into",
    "itself",
    "just",
    "keep",
    "known",
    "land",
    "later",
    "leads",
    "life",
    "lives",
    "living",
    "made",
    "make",
    "makes",
    "many",
    "meets",
    "more",
    "most",
    "movie",
    "must",
    "named",
    "need",
    "never",
    "next",
    "only",
    "other",
    "others",
    "over",
    "people",
    "place",
    "season",
    "secret",
    "seems",
    "sent",
    "series",
    "several",
    "since",
    "some",
    "someone",
    "something",
    "soon",
    "starts",
    "still",
    "story",
    "such",
    "take",
    "takes",
    "tells",
    "than",
    "that",
    "their",
    "them",
    "themselves",
    "then",
    "there",
    "these",
    "they",
    "things",
    "this",
    "those",
    "three",
    "through",
    "time",
    "together",
    "tries",
    "trying",
    "turns",
    "under",
    "until",
    "upon",
    "very",
    "wants",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "will",
    "with",
    "within",
    "without",
    "world",
    "would",
    "year",
    "years",
    "young",
    "your",
];

/// Longer words of a text, plural and singular as one.
fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 3)
        // Names say nothing about the kind of story.
        .filter(|word| word.chars().next().is_some_and(char::is_lowercase))
        .map(str::to_lowercase)
        .filter(|word| FILLER.binary_search(&word.as_str()).is_err())
        .map(|word| match word.strip_suffix('s') {
            Some(one) if !one.ends_with('s') => one.to_owned(),
            _ => word,
        })
        .collect()
}

impl Vocabulary {
    pub fn learn<'a>(titles: impl Iterator<Item = &'a TitleSummary>) -> Self {
        let mut counts: HashMap<(u8, String), u32> = HashMap::new();
        let mut total = 0_u32;
        for title in titles {
            total += 1;
            let names: HashSet<_> = raw(title).into_iter().map(|(g, n, _)| (g, n)).collect();
            for name in names {
                *counts.entry(name).or_default() += 1;
            }
        }
        let total = total.max(1) as f32;
        let mut vocabulary = Self::default();
        for ((group, name), count) in counts {
            let share = count as f32 / total;
            let useful = match group {
                3 => count >= MIN_WORD_TITLES && share <= MAX_WORD_SHARE,
                // Someone in a single title connects it with nothing.
                4 | 5 => count >= 2,
                _ => true,
            };
            if useful && let Ok(id) = u32::try_from(vocabulary.rarity.len()) {
                vocabulary.ids.insert((group, name), id);
                vocabulary.rarity.push((1.0 / share).ln() + 0.3);
            }
        }
        vocabulary
    }

    pub fn vector(&self, title: &TitleSummary) -> Vector {
        let mut groups: [Vec<(u32, f32)>; GROUPS] = Default::default();
        for (group, name, strength) in raw(title) {
            if let Some(id) = self.ids.get(&(group, name)) {
                let rarity = self.rarity[*id as usize];
                groups[usize::from(group)].push((*id, strength * rarity));
            }
        }
        let words = &mut groups[3];
        words.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        words.truncate(MAX_WORDS);
        let mut vector = Vector::new();
        for (features, weight) in groups.iter_mut().zip(WEIGHTS) {
            scale_to(features, weight);
            vector.append(features);
        }
        vector.sort_unstable_by_key(|(id, _)| *id);
        let length = length_of(&vector);
        // A title of which only year and kind are known would otherwise resemble half the pool.
        for (_, value) in &mut vector {
            *value /= length.max(KNOWN_ENOUGH);
        }
        vector
    }
}

fn length_of(vector: &[(u32, f32)]) -> f32 {
    vector.iter().map(|(_, v)| v * v).sum::<f32>().sqrt()
}

fn scale_to(vector: &mut [(u32, f32)], length: f32) {
    let now = length_of(vector);
    if now > 0.0 {
        for (_, value) in vector {
            *value *= length / now;
        }
    }
}

/// Cosine of two vectors of length 1.
pub fn similarity(a: &Vector, b: &Vector) -> f32 {
    let (mut i, mut j, mut sum) = (0, 0, 0.0);
    while let (Some((x, v)), Some((y, w))) = (a.get(i), b.get(j)) {
        match x.cmp(y) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                sum += v * w;
                i += 1;
                j += 1;
            }
        }
    }
    sum
}

/// Weighted middle of vectors, length 1.
pub fn centre<'a>(vectors: impl Iterator<Item = (&'a Vector, f32)>) -> Vector {
    let mut sum: HashMap<u32, f32> = HashMap::new();
    for (vector, weight) in vectors {
        for (id, value) in vector {
            *sum.entry(*id).or_default() += value * weight;
        }
    }
    let mut vector: Vector = sum.into_iter().collect();
    vector.sort_unstable_by_key(|(id, _)| *id);
    scale_to(&mut vector, 1.0);
    vector
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filler_is_sorted_for_the_search() {
        assert!(FILLER.is_sorted());
    }

    #[test]
    fn words_leave_out_names_and_filler() {
        let found = words("While Alice fights dragons, the dragon sleeps with others.");
        assert_eq!(found, ["fight", "dragon", "sleep"].map(String::from).into());
    }
}
