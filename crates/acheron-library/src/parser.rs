//! What a file name and its folders say about the content.

use std::sync::LazyLock;

use acheron_core::media::MediaKind;
use chrono::{Datelike as _, Utc};
use regex::{Captures, Regex};

use crate::names::{Name, Similarity};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Candidate {
    pub name: String,
    pub year: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPath {
    /// Possible titles, most likely first; at least one.
    pub candidates: Vec<Candidate>,
    /// False if the only candidate is the bare file name, for example "Folge 3".
    pub is_named: bool,
    pub kind: MediaKind,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub imdb_id: Option<String>,
    pub resolution: Option<String>,
}

/// `path` is relative to the library folder, separated by `/`.
pub fn parse(path: &str) -> ParsedPath {
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let file_name = parts.pop().unwrap_or(path);
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    parts.reverse();

    let mut folders: Vec<Segment> = parts.iter().map(|p| Segment::folder(p)).collect();
    let folder_season = folders.iter().take(2).find_map(|f| f.season);
    let mut file = Segment::file(stem, folder_season);
    // "Series.S01E02.1080p-GRP/a8f3c9.mkv": the release folder knows more than the file.
    if file.episode.is_none() && folders.first().is_some_and(|f| f.episode.is_some()) {
        file = folders.remove(0);
    }

    let season = file.season.or(folder_season);
    let is_series = file.is_series || folder_season.is_some();
    let mut candidates = if is_series {
        series_candidates(&file, &folders)
    } else {
        movie_candidates(&file, folders.first())
    };
    // German releases write "Ueber", a search only knows "Über".
    if LANGUAGE.is_match(&path.replace(['_', '.'], " ")) {
        let restored: Vec<Candidate> = candidates.iter().filter_map(with_umlauts).collect();
        candidates.extend(restored);
    }
    let mut seen = Vec::new();
    candidates.retain(|c| {
        let key = (Name::new(&c.name).key().to_owned(), c.year);
        let new = !key.0.is_empty() && !seen.contains(&key);
        seen.push(key);
        new
    });
    let is_named = !candidates.is_empty();
    if !is_named {
        candidates.push(Candidate {
            name: stem.to_owned(),
            year: None,
        });
    }

    let mut names = std::iter::once(&stem).chain(&parts);
    ParsedPath {
        candidates,
        is_named,
        kind: if is_series {
            MediaKind::Series
        } else {
            MediaKind::Movie
        },
        season,
        episode: file.episode,
        imdb_id: names.clone().find_map(|n| imdb_id(n)),
        resolution: names.find_map(|n| resolution(n)),
    }
}

fn with_umlauts(candidate: &Candidate) -> Option<Candidate> {
    let mut name = candidate.name.clone();
    for (two, one) in [
        ("ae", "ä"),
        ("oe", "ö"),
        ("ue", "ü"),
        ("Ae", "Ä"),
        ("Oe", "Ö"),
        ("Ue", "Ü"),
    ] {
        name = name.replace(two, one);
    }
    (name != candidate.name).then_some(Candidate {
        name,
        year: candidate.year,
    })
}

fn series_candidates(file: &Segment, folders: &[Segment]) -> Vec<Candidate> {
    // The folder of a season, or the one above "Season 01", is named by the series.
    let series_folder = folders
        .iter()
        .position(|f| f.season.is_some())
        .and_then(|i| {
            if folders[i].is_only_season() {
                folders.get(i + 1)
            } else {
                folders.get(i)
            }
        })
        .filter(|f| !f.is_only_season() && !f.is_category());
    let parent = folders.first().filter(|f| !f.is_category());
    let same_name = |f: &&Segment| {
        f.year.is_some()
            && Name::new(&f.title).compare(&Name::new(&file.title)) == Some(Similarity::Exact)
    };
    let first = series_folder.or_else(|| parent.filter(|f| file.title.is_empty() || same_name(f)));
    first
        .into_iter()
        .chain([file])
        .chain(parent.filter(|f| f.year.is_some()))
        .flat_map(Segment::candidates)
        .collect()
}

fn movie_candidates(file: &Segment, folder: Option<&Segment>) -> Vec<Candidate> {
    let folder = folder.filter(|f| {
        let dated = f.year.is_some() && !f.is_year_range && file.year.is_none();
        dated || (file.is_meaningless() && !f.is_category())
    });
    folder
        .into_iter()
        .chain([file])
        .flat_map(Segment::candidates)
        .collect()
}

/// One file or folder name taken apart.
#[derive(Debug, Default)]
struct Segment {
    title: String,
    /// Other readings of the same text.
    alternatives: Vec<Candidate>,
    year: Option<u16>,
    /// "(2011-2019)": a series or a collection.
    is_year_range: bool,
    is_series: bool,
    season: Option<u32>,
    episode: Option<u32>,
}

/// Position and numbers of "S01E02" and the like.
struct Marker {
    start: usize,
    end: usize,
    season: Option<u32>,
    episode: Option<u32>,
}

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("valid pattern"));
    };
}

regex!(IMDB, r"(?i)(?:^|[^a-z0-9])(tt\d{7,9})(?:[^0-9]|$)");
regex!(
    ID_TAG,
    r"(?i)[\[({](?:tt\d{7,9}|(?:imdb|tvdb|tmdb|anidb|anilist|tvmaze|kitsu|mal)(?:id)?[-=: ][^\])}]*)[\])}]|\btt\d{7,9}\b"
);
regex!(GROUP, r"^\s*(?:\[[^\]]*\]|【[^】]*】)[\s._-]*");
regex!(SITE, r"(?i)^\s*(?:www\.\S+?\.[a-z]{2,4})\s*-?\s+");

regex!(
    SEASON_EPISODE,
    r"(?i)(?:^|[^a-z0-9])(?P<m>s(?P<s>\d{1,4})[ .-]*(?:episode|folge|ep|e)[ .-]*(?P<e>\d{1,4}))"
);
regex!(
    CROSS,
    r"(?i)(?:^|[^a-z0-9])(?P<m>(?P<s>\d{1,2})x(?P<e>\d{2,3}))(?:\D|$)"
);
regex!(
    WORDS,
    r"(?i)\b(?P<m>(?:season|staffel|saison|series)\s*(?P<s>\d{1,3})\W{0,4}(?:episode|folge|ep|e)\W{0,2}(?P<e>\d{1,4}))\b"
);
regex!(
    DATE,
    r"\b(?P<m>(?:19|20)\d\d[ .-](?:0[1-9]|1[0-2])[ .-](?:0[1-9]|[12]\d|3[01]))\b"
);
regex!(
    EPISODE,
    r"(?i)\b(?P<m>(?:(?:episode|folge|ep)\W{0,2}(?P<e>\d{1,4})|e(?P<e2>\d{2,4})))(?:v\d)?\b"
);
regex!(
    DASH,
    r"(?i)(?P<m>\s-\s+(?P<e>\d{1,4}))(?:v\d)?(?:\s*[\[(]|\s+-\s|\s+\d{3,4}p|\s*$)"
);
regex!(
    SEASON,
    r"(?i)(?:^(?P<m1>(?P<s1>\d{1,2})\.?\s*staffel\b)|\b(?P<m>(?:season|staffel|saison)\s*(?P<s>\d{1,4})|s(?P<s3>\d{1,2}))\b)"
);
// "Series 1" is a season in British folders, but "Series 05" can be an episode of "Series".
regex!(
    SERIES_FOLDER,
    r"(?i)^(?P<m>series\s*(?P<s>\d{1,2}))(?:$|\s*[\[(])"
);
regex!(
    TRAILING_SEASON,
    r"(?i)\s+(?:(?:season|staffel)\s*(?P<s>\d{1,2})|s(?P<s2>\d{1,2})|(?P<s3>\d{1,2})(?:st|nd|rd|th)\s+season)$"
);
regex!(
    LEADING_NUMBER,
    r"(?i)^(?:e|ep)?\s*(\d{1,3})(?:v\d)?(?:[\s.)_-]|$)"
);
regex!(TRAILING_NUMBER, r"(?i)\s(\d{1,3})(?:v\d)?$");

regex!(
    BRACKET_YEAR,
    r"[(\[](\d{4})(?P<range>\s*[-–]\s*(?:\d{4})?\s*)?[)\]]"
);
regex!(PLAIN_YEAR, r"\b\d{4}\b");
regex!(YEAR_NEXT, r"^\W*(?:19|20)\d\d\b");
regex!(
    TECHNICAL,
    r"(?i)\b(?:\d{3,4}[pi]|4k|uhd|blu-?ray|bd-?rip|br-?rip|dvd-?rip|dvd-?r|dvd|web-?dl|web-?rip|web(?:\s+[hx]\s?26[45]|\s+\d{3,4}p)|hdtv(?:rip)?|hd-?rip|remux|[hx][ .]?26[45]|hevc|avc|av1|xvid|divx|(?:8|10)-?bit|dts(?:-?hd)?|truehd|e?ac3d?|ddp?\s?[257][ .]1|aac(?:\s?[25][ .][01])?|hdr10|hdr)\b"
);
regex!(RESOLUTION, r"(?i)\b(?:(\d{3,4})[pi]|(4k|uhd))\b");
regex!(LANGUAGE, r"(?i)\b(?:german|deutsch|ger)\b");
regex!(
    TRAILING_RELEASE_WORDS,
    r"(?i)(?:\s+(?:german|deutsch|ger|english|french|dl|dual|dubbed|subbed|omu|multi|ml|uncut|extended|unrated|remastered|proper|repack|internal|complete|limited|theatrical|imax|3d|director'?s cut))+$"
);
regex!(COUNTRY, r"(?i)\s+\(?(us|uk|au|nz|ca)\)?$");
regex!(COMMENT, r"\s*\([^)]*\)");
regex!(
    OBFUSCATED,
    r"(?i)^(?:[0-9a-f]{12,}|(?:[a-z]+\d|\d+[a-z])[a-z0-9]{14,})$"
);

fn number(captures: &Captures<'_>, names: &[&str]) -> Option<u32> {
    names
        .iter()
        .find_map(|n| captures.name(n))?
        .as_str()
        .parse()
        .ok()
}

fn imdb_id(name: &str) -> Option<String> {
    Some(IMDB.captures(name)?[1].to_ascii_lowercase())
}

fn resolution(name: &str) -> Option<String> {
    let name = name.replace(['_', '.'], " ");
    let captures = RESOLUTION.captures(&name)?;
    Some(match captures.get(1) {
        Some(lines) => format!("{}p", lines.as_str()),
        None => "2160p".to_owned(),
    })
}

fn valid_year(text: &str) -> Option<u16> {
    let next_year = Utc::now().year() + 1;
    text.parse()
        .ok()
        .filter(|y| (1900..=next_year).contains(&i32::from(*y)))
}

impl Segment {
    fn folder(name: &str) -> Self {
        if matches!(
            name.to_lowercase().as_str(),
            "specials" | "special" | "season 0" | "season 00"
        ) {
            return Self {
                is_series: true,
                season: Some(0),
                ..Self::default()
            };
        }
        let (text, _) = clean(name);
        let marker = strong_marker(&text)
            .or_else(|| season_marker(&text))
            .or_else(|| marker(&SERIES_FOLDER.captures(&text)?));
        Self::new(&text, marker.as_ref())
    }

    fn file(stem: &str, folder_season: Option<u32>) -> Self {
        let (text, has_group) = clean(stem);
        let is_numbered = has_group || folder_season.is_some();
        let marker = strong_marker(&text)
            .or_else(|| {
                weak_marker(&text).filter(|m| is_numbered || !YEAR_NEXT.is_match(&text[m.end..]))
            })
            .or_else(|| season_marker(&text));
        let mut segment = Self::new(&text, marker.as_ref());
        if segment.episode.is_none() && is_numbered {
            segment.find_plain_number(&text, folder_season);
        }
        segment
    }

    fn new(text: &str, marker: Option<&Marker>) -> Self {
        let technical = TECHNICAL.find(text).map_or(text.len(), |m| m.start());
        let limit = marker.map_or(technical, |m| m.start.min(technical));
        let head = &text[..limit];

        let bracket = BRACKET_YEAR
            .captures_iter(head)
            .filter_map(|c| {
                Some((
                    c.get(0)?.start(),
                    valid_year(&c[1])?,
                    c.name("range").is_some(),
                ))
            })
            .last();
        // At the start it is the title itself: "1917", "2012".
        let plain = PLAIN_YEAR
            .find_iter(head)
            .filter(|m| m.start() > 0)
            .filter_map(|m| Some((m.start(), valid_year(m.as_str())?, false)))
            .last();
        let year = bracket.or(plain);

        let cut = year.map_or(limit, |(start, ..)| start);
        let tag = head.match_indices('[').map(|(i, _)| i).find(|i| *i > 0);
        let cut = tag.map_or(cut, |i| cut.min(i));
        let title = trim(&head[..cut]);

        let mut segment = Self {
            year: year.map(|(_, y, _)| y),
            is_year_range: year.is_some_and(|(.., range)| range),
            is_series: marker.is_some(),
            season: marker.and_then(|m| m.season),
            episode: marker.and_then(|m| m.episode),
            ..Self::default()
        };
        segment.read_title(title, &text[cut..], bracket.is_none());
        segment
    }

    /// Splits off everything that is not part of the title. `rest` is the text behind it.
    fn read_title(&mut self, title: &str, rest: &str, is_scene: bool) {
        let mut title = title.to_owned();
        if self.is_series
            && let Some(c) = TRAILING_SEASON.captures(&title)
        {
            self.season = self.season.or_else(|| number(&c, &["s", "s2", "s3"]));
            title.truncate(c.get(0).map_or(0, |m| m.start()));
        }

        // "Titel.German.2019" but "The.Good.German.2006" and "The.Darjeeling.Limited.2007".
        let mut alternative = None;
        if is_scene && let Some(words) = TRAILING_RELEASE_WORDS.find(&title) {
            let is_release_info = self.year.is_none()
                || (LANGUAGE.is_match(words.as_str()) && !LANGUAGE.is_match(rest));
            if is_release_info {
                let short = title[..words.start()].to_owned();
                alternative = Some(std::mem::replace(&mut title, short));
            }
        }

        let country = COUNTRY.captures(&title).map(|c| {
            let start = c.get(0).map_or(0, |m| m.start());
            (title[..start].to_owned(), c[1].to_ascii_lowercase())
        });
        if country.is_none() {
            let without_comments = COMMENT.replace_all(&title, "").into_owned();
            trim(&without_comments).clone_into(&mut title);
        }

        let mut alternatives = Vec::new();
        // Catalogs list "The Office" without the country. The first hit is the well-known one,
        // which is only a safe guess for the US version, or together with the year.
        if let Some((short, country)) = country
            && (country == "us" || self.year.is_some())
        {
            alternatives.push(Candidate {
                name: short,
                year: self.year,
            });
        }
        if let Some(name) = alternative {
            alternatives.push(Candidate {
                name,
                year: self.year,
            });
        }
        // "Wonder Woman 1984", "Space 1999"
        if is_scene && let Some(year) = self.year {
            alternatives.push(Candidate {
                name: format!("{title} {year}"),
                year: None,
            });
        }
        self.title = title;
        self.alternatives = alternatives;
    }

    /// "01 - Pilot" or "Title 05" where the surroundings say that it is an episode.
    fn find_plain_number(&mut self, text: &str, folder_season: Option<u32>) {
        if let Some(season) = folder_season
            && let Some(c) = LEADING_NUMBER.captures(text)
            && let Ok(number) = c[1].parse::<u32>()
        {
            // "102" in season 1 is episode 2.
            let episode = if number / 100 == season {
                number % 100
            } else {
                number
            };
            if episode > 0 {
                self.episode = Some(episode);
                self.title.clear();
                self.alternatives.clear();
            }
        } else if let Some(c) = TRAILING_NUMBER.captures(&self.title) {
            // Without a season folder "Mob Psycho 100" is more likely a title.
            if folder_season.is_some() || c[1].len() == 2 {
                self.episode = c[1].parse().ok();
                self.title.truncate(c.get(0).map_or(0, |m| m.start()));
                self.alternatives.clear();
            }
        }
        self.is_series |= self.episode.is_some();
    }

    fn is_only_season(&self) -> bool {
        self.season.is_some() && self.title.is_empty()
    }

    /// A folder that sorts media and is not named after a title.
    fn is_category(&self) -> bool {
        const CATEGORIES: &[&str] = &[
            "anime",
            "animes",
            "complete",
            "completed",
            "download",
            "downloads",
            "filme",
            "films",
            "incoming",
            "media",
            "medien",
            "movies",
            "neu",
            "new",
            "serien",
            "series",
            "shows",
            "tv",
            "tv shows",
            "tv series",
            "video",
            "videos",
        ];
        self.year.is_none() && CATEGORIES.contains(&self.title.to_lowercase().as_str())
    }

    /// Nothing a person would search for.
    fn is_meaningless(&self) -> bool {
        const GENERIC: &[&str] = &["movie", "film", "video", "main", "title", "cd1", "cd2"];
        let title = self.title.to_lowercase();
        Name::new(&title).is_empty()
            || GENERIC.contains(&title.as_str())
            || OBFUSCATED.is_match(&title)
    }

    fn candidates(&self) -> Vec<Candidate> {
        let mut all = vec![Candidate {
            name: self.title.clone(),
            year: self.year,
        }];
        all.extend(self.alternatives.iter().cloned());
        all.retain(|c| !self.title.is_empty() && !c.name.is_empty());
        all
    }
}

fn trim(text: &str) -> &str {
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || "-._".contains(c));
    let text = text.trim_end_matches(|c: char| c.is_whitespace() || "-_([{,".contains(c));
    // "Mr." and "S.H.I.E.L.D." keep their dot.
    text.strip_suffix(" .").unwrap_or(text)
}

/// Readable text without tags, and whether it started with a "[Group]".
fn clean(name: &str) -> (String, bool) {
    let name = SITE.replace(name, "");
    let name = ID_TAG.replace_all(&name, " ");
    let without_group = GROUP.replace(&name, "");
    let has_group = without_group.len() < name.len() && !without_group.is_empty();
    let name = if has_group { without_group } else { name };
    let count = |c: char| name.matches(c).count();
    // Dots are separators in scene names only.
    let name = if count('.') > count(' ') {
        name.replace(['.', '_'], " ")
    } else {
        name.replace('_', " ")
    };
    let words: Vec<&str> = name.split_whitespace().collect();
    (words.join(" "), has_group)
}

fn marker(captures: &Captures<'_>) -> Option<Marker> {
    let all = ["m", "m1"].iter().find_map(|n| captures.name(n))?;
    Some(Marker {
        start: all.start(),
        end: all.end(),
        season: number(captures, &["s", "s1", "s3"]),
        episode: number(captures, &["e", "e2"]),
    })
}

fn strong_marker(text: &str) -> Option<Marker> {
    [&*SEASON_EPISODE, &*CROSS, &*WORDS]
        .iter()
        .find_map(|r| marker(&r.captures(text)?))
}

/// No series has that many episodes, but "Blade Runner - 2049" exists.
const MAX_EPISODE: u32 = 1899;

/// A date, or only a number after "Episode" or a dash, which movie titles have as well.
fn weak_marker(text: &str) -> Option<Marker> {
    // Daily shows: a series, but the date does not tell the episode.
    if let Some(c) = DATE.captures(text) {
        return marker(&c);
    }
    [&*EPISODE, &*DASH]
        .iter()
        .filter_map(|r| marker(&r.captures(text)?))
        .find(|m| m.episode.is_some_and(|e| e <= MAX_EPISODE))
}

fn season_marker(text: &str) -> Option<Marker> {
    marker(&SEASON.captures(text)?)
}

#[cfg(test)]
mod tests;
