//! Rows and hero of the home page.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use acheron_core::media::{CatalogInfo, MediaKind, TitleSummary};
use acheron_core::user::Progress;
use chrono::NaiveDate;
use serde::Serialize;

/// The hero comes from the top of the catalog, the rest is less known.
const HERO_CANDIDATES: usize = 12;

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

/// A title with a large picture, the same one all day. The choice hangs on the title and not on
/// its position, so a reordered catalog does not change it.
pub fn hero(items: &[TitleSummary], day: NaiveDate) -> Option<TitleSummary> {
    let has_text = |t: &TitleSummary| t.description.as_ref().is_some_and(|d| !d.is_empty());
    items
        .iter()
        .take(HERO_CANDIDATES)
        .filter(|t| t.background.is_some())
        .max_by_key(|t| {
            let mut hasher = DefaultHasher::new();
            (day, &t.id).hash(&mut hasher);
            (has_text(t), t.logo.is_some(), hasher.finish())
        })
        .cloned()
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
    fn the_hero_is_illustrated_and_stable_for_a_day() {
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let mut items: Vec<_> = (0..8)
            .map(|i| title(&format!("t{i}"), true, "text"))
            .collect();
        items.push(title("plain", false, "text"));
        items.push(title("silent", true, ""));
        let chosen = hero(&items, day);
        assert!(chosen.is_some());
        items.reverse();
        assert_eq!(hero(&items, day), chosen);

        let over_a_month: std::collections::HashSet<_> = day
            .iter_days()
            .take(30)
            .map(|d| hero(&items, d).unwrap().id)
            .collect();
        assert!(over_a_month.len() > 3);
        assert!(!over_a_month.contains("plain") && !over_a_month.contains("silent"));
        assert_eq!(hero(&[title("plain", false, "text")], day), None);
    }
}
