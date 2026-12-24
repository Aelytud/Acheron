//! Finds the title of a file. Only confident matches count, the rest is left to a person.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use acheron_core::CoreError;
use acheron_core::media::{LibraryFile, MediaKind, TitleDetail, TitleSummary};
use acheron_core::ports::Metadata;
use futures_util::{StreamExt as _, stream};

use crate::names::Name;
use crate::parser::{Candidate, ParsedPath};
use crate::plan::PlannedFile;

mod choice;

use choice::{FirstHit, best_match, first_hit, place_of};

const PARALLEL_LOOKUPS: usize = 4;
/// After that many failures the addon is down; asking on would only prolong the scan.
const MAX_FAILURES: u32 = 3;

/// Season and episode as the file name counts them.
type Place = (Option<u32>, Option<u32>);

#[derive(Default)]
pub struct Matches {
    /// Files that got a title.
    pub files: Vec<LibraryFile>,
    /// Why some titles could not be looked up.
    pub problem: Option<String>,
}

/// Looks up the titles of all files that have none and are not locked.
pub async fn find_matches(metadata: &dyn Metadata, files: &[PlannedFile]) -> Matches {
    let mut groups: BTreeMap<Wanted, Vec<&LibraryFile>> = BTreeMap::new();
    for PlannedFile { file, parsed, .. } in files {
        let is_open = file.title_id.is_none() && !file.match_locked;
        // A series file without an episode cannot be placed.
        if is_open && (file.kind == MediaKind::Movie || file.episode.is_some()) {
            groups.entry(Wanted::new(parsed)).or_default().push(file);
        }
    }

    let mut matcher = Matcher::new(metadata);
    let wanted = groups
        .iter()
        .map(|(w, files)| {
            (
                w.clone(),
                files.iter().map(|f| (f.season, f.episode)).collect(),
            )
        })
        .collect();
    let found = matcher.find(wanted).await;
    let matches: Vec<(&LibraryFile, &TitleSummary)> = groups
        .iter()
        .filter_map(|(wanted, files)| Some((found.get(wanted)?, files)))
        .flat_map(|(title, files)| files.iter().map(move |f| (*f, title)))
        .collect();

    let unnumbered: Vec<(String, u32)> = matches
        .iter()
        .filter(|(f, _)| f.kind == MediaKind::Series && f.season.is_none())
        .filter_map(|(f, title)| Some((title.id.clone(), f.episode?)))
        .collect();
    let places = matcher.number_episodes(&unnumbered).await;

    let files = matches
        .into_iter()
        .filter_map(|(file, title)| {
            let mut file = file.clone();
            if file.kind == MediaKind::Series && file.season.is_none() {
                let (season, episode) = places.get(&(title.id.clone(), file.episode?))?;
                (file.season, file.episode) = (Some(*season), Some(*episode));
            }
            set_title(&mut file, Some(title));
            Some(file)
        })
        .collect();
    Matches {
        files,
        problem: matcher.problem.into_inner().ok().flatten(),
    }
}

pub fn set_title(file: &mut LibraryFile, title: Option<&TitleSummary>) {
    file.title_id = title.map(|t| t.id.clone());
    file.title_name = title.map(|t| t.name.clone());
    file.title_poster = title.and_then(|t| t.poster.clone());
}

/// What files of the same title have in common.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Wanted {
    is_series: bool,
    imdb_id: Option<String>,
    /// With the comparable form of the name; empty if the path does not name a title.
    names: Vec<(String, Candidate)>,
}

impl Wanted {
    fn new(parsed: &ParsedPath) -> Self {
        Self {
            is_series: parsed.kind == MediaKind::Series,
            imdb_id: parsed.imdb_id.clone(),
            names: parsed
                .candidates
                .iter()
                .filter(|_| parsed.is_named)
                .map(|c| (Name::new(&c.name).key().to_owned(), c.clone()))
                .collect(),
        }
    }

    fn kind(&self) -> MediaKind {
        if self.is_series {
            MediaKind::Series
        } else {
            MediaKind::Movie
        }
    }
}

/// Metadata requests of one scan, each of them made once.
struct Matcher<'a> {
    metadata: &'a dyn Metadata,
    searches: HashMap<String, Vec<TitleSummary>>,
    titles: HashMap<(MediaKind, String), Option<TitleDetail>>,
    failures: AtomicU32,
    problem: Mutex<Option<String>>,
}

impl<'a> Matcher<'a> {
    fn new(metadata: &'a dyn Metadata) -> Self {
        Self {
            metadata,
            searches: HashMap::new(),
            titles: HashMap::new(),
            failures: AtomicU32::new(0),
            problem: Mutex::new(None),
        }
    }

    /// `wanted` with the season and episode of each of its files.
    async fn find(
        &mut self,
        wanted: BTreeMap<Wanted, Vec<Place>>,
    ) -> BTreeMap<Wanted, TitleSummary> {
        let mut found = BTreeMap::new();
        let ids = wanted
            .keys()
            .filter_map(|w| Some((w.kind(), w.imdb_id.clone()?)))
            .collect();
        self.load_titles(ids).await;
        let mut open = Vec::new();
        for w in wanted.keys() {
            let by_id = w
                .imdb_id
                .as_ref()
                .map(|id| self.titles.get(&(w.kind(), id.clone())));
            match by_id {
                Some(Some(Some(detail))) => {
                    found.insert(w.clone(), detail.summary.clone());
                }
                // The request failed: the id still wins, next time.
                Some(None) => {}
                Some(Some(None)) | None => open.push(w),
            }
        }

        // Second choices are only searched when the first one did not fit.
        let by_name = open.clone();
        let mut round = 0;
        while !open.is_empty() {
            open.retain(|w| w.names.len() > round);
            self.search(open.iter().map(|w| &w.names[round])).await;
            open.retain(|w| {
                let (key, candidate) = &w.names[round];
                let results = self.searches.get(key).map_or(&[][..], Vec::as_slice);
                let best = best_match(candidate, w.kind(), results);
                if let Some(title) = best {
                    found.insert((*w).clone(), title.clone());
                }
                best.is_none()
            });
            round += 1;
        }

        let hits: Vec<(&Wanted, Vec<(TitleSummary, bool)>)> = by_name
            .into_iter()
            .filter(|w| !found.contains_key(*w))
            .map(|w| (w, self.first_hits(w)))
            .collect();
        let undated = hits
            .iter()
            .flat_map(|(_, hits)| hits)
            .filter(|(_, is_dated)| !is_dated)
            .map(|(title, _)| (title.kind, title.id.clone()))
            .collect();
        self.load_titles(undated).await;
        for (w, hits) in hits {
            let hit = hits
                .into_iter()
                .find(|(title, is_dated)| *is_dated || self.has_episodes(title, &wanted[w]));
            if let Some((title, _)) = hit {
                found.insert(w.clone(), title);
            }
        }
        found
    }

    /// First results for every name of the title, and whether the year fits.
    fn first_hits(&self, wanted: &Wanted) -> Vec<(TitleSummary, bool)> {
        // After a failed search nobody knows whether a title of the same name exists.
        if !wanted
            .names
            .iter()
            .all(|(key, _)| self.searches.contains_key(key))
        {
            return Vec::new();
        }
        let is_dated = wanted.names.iter().any(|(_, c)| c.year.is_some());
        wanted
            .names
            .iter()
            .filter(|(_, c)| c.year.is_some() == is_dated)
            .filter_map(
                |(key, c)| match first_hit(c, wanted.kind(), &self.searches[key])? {
                    FirstHit::Dated(title) => Some((title.clone(), true)),
                    FirstHit::Undated(title) => Some((title.clone(), false)),
                },
            )
            .collect()
    }

    fn has_episodes(&self, title: &TitleSummary, places: &[Place]) -> bool {
        let detail = self.titles.get(&(title.kind, title.id.clone()));
        detail.and_then(Option::as_ref).is_some_and(|detail| {
            places.iter().all(|(season, episode)| {
                detail
                    .episodes
                    .iter()
                    .any(|e| (Some(e.season), Some(e.episode)) == (*season, *episode))
            })
        })
    }

    /// Season and episode for files that only count episodes, by title id and number.
    async fn number_episodes(
        &mut self,
        files: &[(String, u32)],
    ) -> HashMap<(String, u32), (u32, u32)> {
        let ids = files
            .iter()
            .map(|(id, _)| (MediaKind::Series, id.clone()))
            .collect();
        self.load_titles(ids).await;
        files
            .iter()
            .filter_map(|(id, number)| {
                let detail = self
                    .titles
                    .get(&(MediaKind::Series, id.clone()))?
                    .as_ref()?;
                let place = place_of(&detail.episodes, *number)?;
                Some(((id.clone(), *number), place))
            })
            .collect()
    }

    async fn search(&mut self, names: impl Iterator<Item = &(String, Candidate)>) {
        let missing: BTreeMap<String, String> = names
            .filter(|(key, _)| !self.searches.contains_key(key))
            .map(|(key, candidate)| (key.clone(), candidate.name.clone()))
            .collect();
        let this = &*self;
        let results: Vec<_> = stream::iter(missing)
            .map(|(key, name)| async move {
                let results = this.request(this.metadata.search(&name)).await??;
                Some((key, results))
            })
            .buffer_unordered(PARALLEL_LOOKUPS)
            .filter_map(std::future::ready)
            .collect()
            .await;
        self.searches.extend(results);
    }

    /// Titles that do not exist are remembered as `None`, failed requests not at all.
    async fn load_titles(&mut self, mut ids: Vec<(MediaKind, String)>) {
        ids.sort_by(|a, b| (a.0.as_str(), &a.1).cmp(&(b.0.as_str(), &b.1)));
        ids.dedup();
        ids.retain(|id| !self.titles.contains_key(id));
        let this = &*self;
        let results: Vec<_> = stream::iter(ids)
            .map(|(kind, id)| async move {
                let detail = this.request(this.metadata.title(kind, &id)).await?;
                Some(((kind, id), detail))
            })
            .buffer_unordered(PARALLEL_LOOKUPS)
            .filter_map(std::future::ready)
            .collect()
            .await;
        self.titles.extend(results);
    }

    /// `None` = failed, `Some(None)` = does not exist.
    async fn request<T>(
        &self,
        request: impl Future<Output = Result<T, CoreError>>,
    ) -> Option<Option<T>> {
        if self.failures.load(Ordering::Relaxed) >= MAX_FAILURES {
            return None;
        }
        let error = match request.await {
            Ok(value) => return Some(Some(value)),
            Err(CoreError::NotFound(_)) => return Some(None),
            Err(error) => error,
        };
        self.failures.fetch_add(1, Ordering::Relaxed);
        let text = if let CoreError::Internal(error) = &error {
            tracing::warn!(%error, "title lookup failed");
            "internal error, see the server log".to_owned()
        } else {
            error.to_string()
        };
        if let Ok(mut problem) = self.problem.lock() {
            problem.get_or_insert(text);
        }
        None
    }
}
