//! Which search result is the title of a file.

use acheron_core::media::{Episode, MediaKind, TitleSummary};

use crate::names::{Name, Similarity};
use crate::parser::Candidate;

/// Season and episode of the `number`th episode.
pub fn place_of(episodes: &[Episode], number: u32) -> Option<(u32, u32)> {
    let mut regular: Vec<(u32, u32)> = episodes
        .iter()
        .filter(|e| e.season > 0)
        .map(|e| (e.season, e.episode))
        .collect();
    regular.sort_unstable();
    regular.dedup();
    let (Some(first), Some(last)) = (regular.first(), regular.last()) else {
        return Some((1, number));
    };
    if first.0 == last.0 {
        return Some((first.0, number));
    }
    let index = usize::try_from(number).ok()?.checked_sub(1)?;
    regular.get(index).copied()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum YearFit {
    Same,
    /// Unknown on one side.
    Open,
    /// Release dates differ between countries.
    Near,
}

/// The best result with the same name.
pub fn best_match<'t>(
    wanted: &Candidate,
    kind: MediaKind,
    results: &'t [TitleSummary],
) -> Option<&'t TitleSummary> {
    let name = Name::new(&wanted.name);
    let mut fits: Vec<_> = results
        .iter()
        .filter(|t| t.kind == kind)
        .filter_map(|t| {
            let year = compare_years(wanted.year, first_year(t))?;
            Some(((compare_names(&name, &t.name, year)?, year), t))
        })
        .collect();
    // IMDb ids first: they count seasons like the files do, other catalogs often have one title
    // per season. The sort is stable, so the best result of the search stays first.
    fits.sort_by_key(|(rank, t)| (*rank, !t.id.starts_with("tt")));
    let (rank, best) = fits.first()?;
    // Without a year a remake cannot be told from the original. Names of series rarely carry one
    // and are less often reused, there the best known one is taken.
    let is_ambiguous = kind == MediaKind::Movie
        && wanted.year.is_none()
        && fits
            .iter()
            .any(|(r, t)| r == rank && first_year(t) != first_year(best));
    (!is_ambiguous).then_some(best)
}

/// A result whose name says nothing about the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FirstHit<'t> {
    /// The year fits.
    Dated(&'t TitleSummary),
    /// A series that must have the episodes of the files.
    Undated(&'t TitleSummary),
}

/// Catalogs find translated titles but answer with the original name: "Der Pate" gives "The
/// Godfather". The order of the results then replaces the name, with a second proof.
pub fn first_hit<'t>(
    wanted: &Candidate,
    kind: MediaKind,
    results: &'t [TitleSummary],
) -> Option<FirstHit<'t>> {
    const TOP: usize = 3;
    let name = Name::new(&wanted.name);
    let has_same_name = results.iter().any(|t| {
        t.kind == kind
            && matches!(
                name.compare(&Name::new(&t.name)),
                Some(Similarity::Exact | Similarity::Loose)
            )
    });
    if has_same_name {
        return None;
    }
    // Other catalogs (anime) answer every search with something that sounds similar.
    let hits: Vec<_> = results
        .iter()
        .filter(|t| t.kind == kind && t.id.starts_with("tt"))
        .collect();
    let first = *hits.first()?;
    if wanted.year.is_none() {
        return (kind == MediaKind::Series).then_some(FirstHit::Undated(first));
    }

    let fit = |t: &TitleSummary| compare_years(wanted.year, first_year(t));
    let same_year: Vec<usize> = (0..hits.len())
        .filter(|i| fit(hits[*i]) == Some(YearFit::Same))
        .collect();
    let in_top = same_year.iter().filter(|i| **i < TOP).count();
    let index = match same_year.first() {
        Some(0) => 0,
        Some(index) if in_top == 1 => *index,
        None if fit(first) == Some(YearFit::Near) => 0,
        _ => return None,
    };
    Some(FirstHit::Dated(hits[index]))
}

fn first_year(title: &TitleSummary) -> Option<u16> {
    title.year.as_ref()?.get(..4)?.parse().ok()
}

fn compare_years(wanted: Option<u16>, actual: Option<u16>) -> Option<YearFit> {
    match (wanted, actual) {
        (Some(a), Some(b)) => match a.abs_diff(b) {
            0 => Some(YearFit::Same),
            1 => Some(YearFit::Near),
            _ => None,
        },
        _ => Some(YearFit::Open),
    }
}

/// Names that only resemble each other need the same year as a second proof.
fn compare_names(wanted: &Name, title: &str, year: YearFit) -> Option<Similarity> {
    let similarity = wanted.compare(&Name::new(title));
    if year != YearFit::Same {
        return similarity.filter(|s| *s != Similarity::Fuzzy);
    }
    similarity.or_else(|| {
        // "Dune" for "Dune: Part One"
        let (main, _) = title.split_once(": ").or_else(|| title.split_once(" - "))?;
        (wanted.compare(&Name::new(main))? == Similarity::Exact).then_some(Similarity::Fuzzy)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: &str, name: &str, year: &str) -> TitleSummary {
        TitleSummary {
            id: id.into(),
            kind: MediaKind::Movie,
            name: name.into(),
            poster: None,
            background: None,
            logo: None,
            description: None,
            year: (!year.is_empty()).then(|| year.into()),
            rating: None,
            genres: Vec::new(),
            traits: acheron_core::media::Traits::default(),
        }
    }

    fn best(name: &str, year: Option<u16>, results: &[TitleSummary]) -> Option<String> {
        let wanted = Candidate {
            name: name.into(),
            year,
        };
        best_match(&wanted, MediaKind::Movie, results).map(|t| t.id.clone())
    }

    #[test]
    fn takes_only_confident_matches() {
        let dunes = [
            title("tt1", "Dune: Part One", "2021"),
            title("tt2", "Dune", "1984"),
            title("tt3", "Dune Drifter", "2020"),
        ];
        assert_eq!(best("Dune", Some(1984), &dunes).as_deref(), Some("tt2"));
        assert_eq!(best("Dune", Some(1985), &dunes).as_deref(), Some("tt2"));
        assert_eq!(best("Dune", Some(2021), &dunes).as_deref(), Some("tt1"));
        assert_eq!(best("Dune", Some(2020), &dunes), None);
        assert_eq!(best("Dune", Some(2000), &dunes), None);
        assert_eq!(best("Arrakis", None, &dunes), None);

        let ground = [title("tt1", "The Frozen Ground", "2013")];
        assert_eq!(best("Frozen", Some(2013), &ground), None);
        let typo = [title("tt1", "The Shawshank Redemption", "1994")];
        let name = "The Shawshenk Redemption";
        assert_eq!(best(name, Some(1994), &typo).as_deref(), Some("tt1"));
        assert_eq!(best(name, None, &typo), None);
    }

    fn hit(year: Option<u16>, kind: MediaKind, results: &[TitleSummary]) -> Option<String> {
        let wanted = Candidate {
            name: "Der Pate".into(),
            year,
        };
        first_hit(&wanted, kind, results).map(|hit| match hit {
            FirstHit::Dated(t) => t.id.clone(),
            FirstHit::Undated(t) => format!("{}?", t.id),
        })
    }

    #[test]
    fn translated_titles_need_a_fitting_year() {
        let years = |years: &[&str]| -> Vec<TitleSummary> {
            (1..)
                .zip(years)
                .map(|(n, year)| title(&format!("tt{n}"), &format!("Original {n}"), year))
                .collect()
        };
        for (results, expected) in [
            (vec!["1972", "1972"], Some("tt1")),
            (vec!["1973"], Some("tt1")),
            (vec!["1974"], None),
            (vec![""], None),
            // The first result is wrong, one of the next is the only one of that year.
            (vec!["1990", "1972", "1974"], Some("tt2")),
            (vec!["1990", "1972", "1972"], None),
            (vec!["1990", "1991", "1992", "1972"], None),
            (vec!["1990", "1973"], None),
            // One year off only counts while nothing fits better.
            (vec!["1973", "1990", "1972"], Some("tt3")),
            (vec!["1973", "1990", "1991", "1972"], None),
        ] {
            let found = hit(Some(1972), MediaKind::Movie, &years(&results));
            assert_eq!(found.as_deref(), expected, "{results:?}");
        }
        assert_eq!(hit(None, MediaKind::Movie, &years(&["1972"])), None);
    }

    #[test]
    fn the_first_hit_counts_only_without_a_result_of_the_same_name() {
        let same = [
            title("tt1", "The Godfather", "1972"),
            title("tt2", "Der Pate", "2005"),
        ];
        assert_eq!(hit(Some(1972), MediaKind::Movie, &same), None);

        let mut series = [
            title("kitsu:1", "Something similar", "2001"),
            title("tt1", "Original", "2001"),
        ];
        assert_eq!(hit(None, MediaKind::Series, &series), None);
        for t in &mut series {
            t.kind = MediaKind::Series;
        }
        assert_eq!(
            hit(None, MediaKind::Series, &series).as_deref(),
            Some("tt1?")
        );
        assert_eq!(
            hit(Some(2001), MediaKind::Series, &series).as_deref(),
            Some("tt1")
        );
        assert_eq!(hit(Some(2010), MediaKind::Series, &series), None);
    }

    #[test]
    fn remakes_need_a_year_and_the_better_fit_wins() {
        let remakes = [
            title("tt1", "Total Recall", "2012"),
            title("tt2", "Total Recall", "1990"),
        ];
        assert_eq!(best("Total Recall", None, &remakes), None);
        assert_eq!(
            best("Total Recall", None, &remakes[..1]).as_deref(),
            Some("tt1")
        );
        assert_eq!(
            best("Total Recall", Some(1990), &remakes).as_deref(),
            Some("tt2")
        );

        let near = [
            title("tt1", "Film", "2018"),
            title("kitsu:1", "Film", "2019"),
            title("tt3", "Film", "2019"),
        ];
        assert_eq!(best("Film", Some(2019), &near).as_deref(), Some("tt3"));
    }

    #[test]
    fn the_kind_must_fit() {
        let results = [title("tt1", "Fargo", "1996")];
        let wanted = Candidate {
            name: "Fargo".into(),
            year: None,
        };
        assert!(best_match(&wanted, MediaKind::Series, &results).is_none());
    }

    #[test]
    fn counts_episodes_across_seasons() {
        let episode = |season, episode| Episode {
            video_id: String::new(),
            season,
            episode,
            name: String::new(),
            overview: None,
            thumbnail: None,
            released_at: None,
        };
        let two = [episode(1, 1), episode(1, 2), episode(2, 1), episode(0, 1)];
        assert_eq!(place_of(&two, 2), Some((1, 2)));
        assert_eq!(place_of(&two, 3), Some((2, 1)));
        assert_eq!(place_of(&two, 4), None);
        assert_eq!(place_of(&two, 0), None);
        // An episode the catalog does not know yet.
        assert_eq!(place_of(&two[..2], 7), Some((1, 7)));
        assert_eq!(place_of(&[], 7), Some((1, 7)));
    }
}
