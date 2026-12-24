//! Rows and banner of the home page.

use std::collections::HashSet;

use acheron_core::media::{CatalogInfo, MediaKind, TitleSummary};
use acheron_core::user::Progress;
use serde::Serialize;

use crate::recommend::Shelf;

/// The banner shows the top of each catalog, the rest is less known.
const HERO_CANDIDATES: usize = 12;
const HEROES: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStyle {
    Poster,
    Progress,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeRow {
    pub id: String,
    pub title: String,
    /// Why the row is here.
    pub note: Option<String>,
    pub style: RowStyle,
    pub catalog_id: Option<String>,
    pub items: Vec<TitleSummary>,
    pub progress: Vec<Progress>,
}

impl HomeRow {
    pub fn posters(id: &str, title: &str, items: Vec<TitleSummary>) -> Self {
        Self {
            id: id.to_owned(),
            title: title.to_owned(),
            note: None,
            style: RowStyle::Poster,
            catalog_id: None,
            items,
            progress: Vec::new(),
        }
    }

    pub fn progress(id: &str, title: &str, progress: Vec<Progress>) -> Self {
        Self {
            style: RowStyle::Progress,
            progress,
            ..Self::posters(id, title, Vec::new())
        }
    }

    pub fn shelf(shelf: Shelf) -> Self {
        Self {
            note: shelf.note,
            ..Self::posters(&shelf.id, &shelf.title, shelf.items)
        }
    }

    pub fn catalog(info: &CatalogInfo, items: Vec<TitleSummary>) -> Self {
        Self {
            catalog_id: Some(info.id.clone()),
            ..Self::posters(&info.id, &catalog_title(info), items)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.progress.is_empty()
    }
}

/// "Popular" of an addon is offered for movies and series; the row says which one it is.
pub fn catalog_title(info: &CatalogInfo) -> String {
    let name = info.name.trim();
    let lower = name.to_lowercase();
    let says_kind = ["movie", "film", "serie", "show", "anime"]
        .iter()
        .any(|word| lower.contains(word));
    let mut chars = name.chars();
    let name: String = chars
        .next()
        .map_or_default(|c| c.to_uppercase().chain(chars).collect());
    let kind = match info.kind {
        MediaKind::Movie => "movies",
        MediaKind::Series => "series",
    };
    match (name.is_empty(), says_kind) {
        (true, _) => format!("More {kind}"),
        (false, true) => name,
        (false, false) => format!("{name} {kind}"),
    }
}

/// The order of the page: what someone was doing, then recommendations and catalogs in turns.
pub fn arrange(own: Vec<HomeRow>, shelves: Vec<Shelf>, catalogs: Vec<HomeRow>) -> Vec<HomeRow> {
    /// So many recommended rows before the first catalog, then between two of them.
    const FIRST: usize = 2;
    const BETWEEN: usize = 3;
    let mut rows = own;
    let mut shelves = shelves.into_iter().map(HomeRow::shelf);
    rows.extend(shelves.by_ref().take(FIRST));
    for catalog in catalogs {
        rows.push(catalog);
        rows.extend(shelves.by_ref().take(BETWEEN));
    }
    rows.extend(shelves);
    rows.retain(|row| !row.is_empty());
    rows
}

/// Titles for the person and popular ones in turns.
pub fn banner(best: Vec<TitleSummary>, popular: Vec<TitleSummary>) -> Vec<TitleSummary> {
    let mut best = best.into_iter();
    let mut popular = popular.into_iter();
    let mut seen = HashSet::new();
    let mut chosen = Vec::new();
    while chosen.len() < HEROES {
        let pair = [best.next(), popular.next()];
        if pair.iter().all(Option::is_none) {
            break;
        }
        let new = pair
            .into_iter()
            .flatten()
            .filter(|t| seen.insert(t.id.clone()));
        chosen.extend(new);
    }
    chosen.truncate(HEROES);
    chosen
}

/// What the banner turns through: the top titles of the catalogs, taken in turns so that movies
/// and series mix. Only titles with a large picture and a text.
pub fn heroes(catalogs: &[HomeRow]) -> Vec<TitleSummary> {
    let mut tops: Vec<_> = catalogs
        .iter()
        .map(|row| {
            row.items
                .iter()
                .take(HERO_CANDIDATES)
                .filter(|t| t.background.is_some())
                .filter(|t| t.description.as_ref().is_some_and(|d| !d.is_empty()))
        })
        .collect();
    let mut seen = HashSet::new();
    let mut chosen = Vec::new();
    loop {
        let before = chosen.len();
        for top in &mut tops {
            if let Some(title) = top.find(|t| seen.insert((t.kind, t.id.clone()))) {
                chosen.push(title.clone());
                if chosen.len() == HEROES {
                    return chosen;
                }
            }
        }
        if chosen.len() == before {
            return chosen;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, kind: MediaKind) -> CatalogInfo {
        CatalogInfo {
            id: "c".into(),
            kind,
            name: name.into(),
            genres: Vec::new(),
            genre_required: false,
            searchable: false,
            paged: false,
        }
    }

    fn title(id: &str, background: bool, description: &str) -> TitleSummary {
        TitleSummary {
            id: id.into(),
            kind: MediaKind::Movie,
            name: id.into(),
            poster: None,
            background: background.then(|| "https://img.test/b.jpg".into()),
            logo: None,
            description: Some(description.into()),
            year: None,
            rating: None,
            genres: Vec::new(),
            traits: acheron_core::media::Traits::default(),
        }
    }

    #[test]
    fn catalog_titles_name_the_kind_once() {
        let title = |name, kind| catalog_title(&info(name, kind));
        assert_eq!(title("popular", MediaKind::Movie), "Popular movies");
        assert_eq!(title("Popular", MediaKind::Series), "Popular series");
        assert_eq!(title("Top Anime", MediaKind::Series), "Top Anime");
        assert_eq!(title(" ", MediaKind::Movie), "More movies");
    }

    #[test]
    fn the_banner_mixes_the_tops_of_the_catalogs() {
        let row = |ids: &[&str]| {
            let items = ids.iter().map(|id| title(id, true, "text")).collect();
            HomeRow::catalog(&info("Popular", MediaKind::Movie), items)
        };
        let ids =
            |rows: &[HomeRow]| -> Vec<String> { heroes(rows).into_iter().map(|t| t.id).collect() };

        let mut movies = row(&["a", "b", "c", "d", "e"]);
        assert_eq!(
            ids(&[movies.clone(), row(&["x", "a", "y"])]),
            ["a", "x", "b", "y", "c", "d"]
        );

        movies.items[0] = title("a", false, "text");
        movies.items[1] = title("b", true, "");
        assert_eq!(ids(&[movies]), ["c", "d", "e"]);
        assert_eq!(heroes(&[]), []);
    }
}
