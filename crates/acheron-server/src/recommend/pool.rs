//! The titles that can be recommended: the first pages of every catalog and genre, loaded in the
//! background and kept in memory.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use acheron_core::media::{CatalogInfo, CatalogQuery, TitleSummary};
use acheron_core::ports::Metadata;
use chrono::{Datelike as _, Utc};
use futures_util::{StreamExt as _, stream};

use super::features::{Vector, Vocabulary, ideas};

/// Kind to the addons: a full round is a few hundred small requests every six hours.
const PARALLEL: usize = 4;
const MAX_REQUESTS: usize = 260;
const PAGE_TIMEOUT: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_mins(2);
const SKIPPED_GENRES: &[&str] = &["Talk-Show", "Game-Show", "News", "Reality-TV"];
/// Rating assumed for titles without one: a little below average.
const UNKNOWN_QUALITY: f32 = 0.35;

pub struct PoolTitle {
    pub summary: TitleSummary,
    pub vector: Vector,
    pub ideas: Vec<usize>,
    /// 0 to 1.
    pub quality: f32,
    /// 0 to 1, by the best place in a catalog.
    pub popularity: f32,
}

#[derive(Default)]
pub struct Catalogue {
    pub titles: Vec<PoolTitle>,
    pub index: HashMap<String, usize>,
    pub vocabulary: Vocabulary,
}

impl Catalogue {
    /// Titles with their popularity.
    pub fn new(found: HashMap<String, (TitleSummary, f32)>) -> Self {
        let mut found: Vec<_> = found.into_values().collect();
        // Equal scores later keep this order.
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
        let vocabulary = Vocabulary::learn(found.iter().map(|(title, _)| title));
        let titles: Vec<_> = found
            .into_iter()
            .map(|(summary, popularity)| PoolTitle {
                vector: vocabulary.vector(&summary),
                ideas: ideas(&summary),
                quality: quality(&summary, popularity),
                popularity,
                summary,
            })
            .collect();
        Self {
            index: titles
                .iter()
                .enumerate()
                .map(|(i, t)| (t.summary.id.clone(), i))
                .collect(),
            titles,
            vocabulary,
        }
    }

    pub fn get(&self, id: &str) -> Option<&PoolTitle> {
        self.index.get(id).map(|i| &self.titles[*i])
    }
}

/// A 9.5 that hardly anybody knows is worth less than an 8.5 everybody saw.
fn quality(title: &TitleSummary, popularity: f32) -> f32 {
    title.rating.map_or(UNKNOWN_QUALITY, |rating| {
        let raw = ((rating - 4.5) / 4.5).clamp(0.0, 1.0);
        UNKNOWN_QUALITY + (raw - UNKNOWN_QUALITY) * (0.6 + 0.4 * popularity)
    })
}

/// Cheap to clone; empty until the first round is done.
#[derive(Clone, Default)]
pub struct Pool {
    current: Arc<RwLock<Arc<Catalogue>>>,
}

struct Request {
    catalog: String,
    query: CatalogQuery,
    /// Popularity of the first title of the page.
    top: f32,
}

impl Pool {
    pub fn current(&self) -> Arc<Catalogue> {
        Arc::clone(&self.current.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn publish(&self, found: &HashMap<String, (TitleSummary, f32)>) {
        let catalogue = Arc::new(Catalogue::new(found.clone()));
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = catalogue;
    }

    /// Loads now and after every interval until `shutdown` resolves.
    pub fn spawn(
        &self,
        metadata: Arc<dyn Metadata>,
        interval: Duration,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) {
        let pool = self.clone();
        tokio::spawn(async move {
            let work = async {
                loop {
                    let titles = pool.refresh(metadata.as_ref()).await;
                    let pause = if titles == 0 {
                        RETRY
                    } else {
                        interval.max(RETRY)
                    };
                    tokio::time::sleep(pause).await;
                }
            };
            tokio::select! {
                () = shutdown => {}
                () = work => {}
            }
        });
    }

    /// Returns the number of titles. What was there before stays if nothing answers.
    pub async fn refresh(&self, metadata: &dyn Metadata) -> usize {
        let catalogs = match metadata.catalogs().await {
            Ok(catalogs) => catalogs,
            Err(error) => {
                tracing::warn!(%error, "no catalogs for the recommendations");
                return 0;
            }
        };
        let (general, by_genre) = requests(&catalogs, Utc::now().year());
        let mut found = HashMap::new();
        collect(metadata, general, &mut found).await;
        if self.current().titles.is_empty() && !found.is_empty() {
            // Something to show while the genres are loading.
            self.publish(&found);
        }
        collect(metadata, by_genre, &mut found).await;
        if !found.is_empty() {
            self.publish(&found);
        }
        tracing::info!(
            titles = found.len(),
            "titles for the recommendations loaded"
        );
        found.len()
    }
}

/// First the catalogs as they are, then their genres.
fn requests(catalogs: &[CatalogInfo], this_year: i32) -> (Vec<Request>, Vec<Request>) {
    let request = |info: &CatalogInfo, genre: Option<&String>, top| Request {
        catalog: info.id.clone(),
        query: CatalogQuery {
            genre: genre.cloned(),
            skip: 0,
        },
        top,
    };
    let mut general = Vec::new();
    let mut by_genre = Vec::new();
    for info in catalogs {
        if !info.genre_required {
            general.push(request(info, None, 1.0));
        }
        let years = info.genres.iter().any(|g| *g == this_year.to_string());
        for genre in &info.genres {
            let wanted = if years {
                [this_year, this_year - 1]
                    .iter()
                    .any(|y| *genre == y.to_string())
            } else {
                !SKIPPED_GENRES.contains(&genre.as_str())
            };
            if wanted {
                by_genre.push(request(info, Some(genre), 0.75));
            }
        }
    }
    // With many catalogs each of them loses some genres instead of the last ones all of them.
    let budget = MAX_REQUESTS / 2;
    if by_genre.len() > budget {
        let step = by_genre.len().div_ceil(budget);
        by_genre = by_genre.into_iter().step_by(step).collect();
    }
    (general, by_genre)
}

/// Two pages of each request.
async fn collect(
    metadata: &dyn Metadata,
    requests: Vec<Request>,
    found: &mut HashMap<String, (TitleSummary, f32)>,
) {
    let jobs: Vec<_> = requests.into_iter().map(|r| pages(metadata, r)).collect();
    let mut answers = stream::iter(jobs).buffer_unordered(PARALLEL);
    while let Some(titles) = answers.next().await {
        for (title, popularity) in titles {
            found
                .entry(title.id.clone())
                .and_modify(|known| known.1 = known.1.max(popularity))
                .or_insert((title, popularity));
        }
    }
}

async fn pages(metadata: &dyn Metadata, request: Request) -> Vec<(TitleSummary, f32)> {
    let mut titles: Vec<(TitleSummary, f32)> = Vec::new();
    let mut query = request.query;
    for _ in 0..2 {
        let page = tokio::time::timeout(PAGE_TIMEOUT, metadata.catalog(&request.catalog, &query));
        let Ok(Ok(page)) = page.await else { break };
        for title in page.items {
            let place = titles.len() as f32;
            titles.push((title, request.top / (1.0 + place / 40.0)));
        }
        match page.next_skip {
            Some(skip) => query.skip = skip,
            None => break,
        }
    }
    titles
}
