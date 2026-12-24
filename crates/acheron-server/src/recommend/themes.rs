//! Ideas that genres do not name, and the themed rows of the home page.

use acheron_core::media::{MediaKind, TitleSummary};

/// `(name, word starts)`; a word start with a space is a phrase. Matched in name and description.
pub const IDEAS: &[(&str, &[&str])] = &[
    (
        "space",
        &[
            "space",
            "galax",
            "astronaut",
            "planet",
            "spaceship",
            "starship",
            "interstellar",
            "outer space",
            "orbit",
            "alien",
        ],
    ),
    (
        "future",
        &[
            "futur",
            "22nd century",
            "23rd century",
            "24th century",
            "advanced technolog",
            "sci-fi",
            "2049",
            "2077",
        ],
    ),
    (
        "machines",
        &[
            "robot",
            "android",
            "cyborg",
            "artificial intelligence",
            "sentient",
            "cyberpunk",
            "cybernetic",
            "virtual reality",
            "simulation",
            "hacker",
        ],
    ),
    (
        "dystopia",
        &[
            "dystop",
            "totalitarian",
            "post-apocalyp",
            "apocalyp",
            "wasteland",
            "survivors",
            "last humans",
            "overpopul",
        ],
    ),
    (
        "time",
        &[
            "time travel",
            "time loop",
            "time machine",
            "travels back",
            "back in time",
            "timeline",
            "parallel universe",
            "alternate reality",
            "multiverse",
        ],
    ),
    (
        "mind",
        &[
            "memory",
            "memories",
            "amnesia",
            "dream",
            "hallucinat",
            "reality",
            "subconscious",
            "identity",
            "paranoi",
            "psycholog",
        ],
    ),
    (
        "heist",
        &[
            "heist",
            "robbery",
            "robber",
            "steal",
            "thief",
            "thieves",
            "con man",
            "con artist",
            "bank job",
        ],
    ),
    (
        "detective",
        &[
            "detective",
            "investigat",
            "murder",
            "serial killer",
            "homicide",
            "crime scene",
            "whodunit",
            "private eye",
        ],
    ),
    (
        "gangs",
        &[
            "mafia",
            "mob ",
            "gangster",
            "drug lord",
            "cartel",
            "drug dealer",
            "crime family",
            "yakuza",
            "kingpin",
        ],
    ),
    (
        "spies",
        &[
            "spy",
            "spies",
            "secret agent",
            "cia ",
            "mi6",
            "espionage",
            "undercover",
            "double agent",
            "kgb",
        ],
    ),
    (
        "court",
        &[
            "lawyer",
            "courtroom",
            "trial",
            "attorney",
            "judge",
            "law firm",
            "wrongly convicted",
        ],
    ),
    (
        "prison",
        &["prison", "inmate", "jail", "convict", "death row"],
    ),
    (
        "war",
        &[
            "world war",
            "soldier",
            "battlefield",
            "nazi",
            "vietnam war",
            "army",
            "platoon",
            "holocaust",
        ],
    ),
    (
        "history",
        &[
            "medieval",
            "ancient",
            "viking",
            "samurai",
            "roman empire",
            "king ",
            "queen ",
            "19th century",
            "18th century",
            "emperor",
            "gladiator",
        ],
    ),
    (
        "magic",
        &[
            "magic", "wizard", "witch", "dragon", "sorcer", "elves", "kingdom", "prophecy",
            "mythical", "curse",
        ],
    ),
    (
        "heroes",
        &[
            "superhero",
            "superpower",
            "super powers",
            "marvel",
            "gotham",
            "avengers",
            "mutant",
            "vigilante",
            "supervillain",
        ],
    ),
    ("undead", &["zombie", "vampire", "undead", "werewol"]),
    (
        "haunted",
        &[
            "haunted",
            "ghost",
            "demon",
            "possess",
            "exorcis",
            "supernatural",
            "paranormal",
            "occult",
        ],
    ),
    (
        "survival",
        &[
            "survive",
            "stranded",
            "wilderness",
            "shipwreck",
            "lost at sea",
            "mountain",
            "avalanche",
        ],
    ),
    (
        "sea",
        &["ocean", "submarine", "ship ", "pirate", "shark", "island"],
    ),
    (
        "school",
        &[
            "high school",
            "college",
            "university",
            "teenager",
            "classmate",
            "student",
            "coming-of-age",
            "coming of age",
        ],
    ),
    (
        "love",
        &[
            "falls in love",
            "fall in love",
            "love story",
            "romance",
            "lovers",
            "wedding",
            "soulmate",
        ],
    ),
    (
        "family",
        &[
            "family", "father", "mother", "daughter", "son ", "siblings", "brothers", "sisters",
        ],
    ),
    (
        "sports",
        &[
            "boxer",
            "boxing",
            "football",
            "basketball",
            "baseball",
            "racing",
            "race car",
            "coach",
            "tournament",
            "olympic",
        ],
    ),
    (
        "music",
        &[
            "musician",
            "band ",
            "singer",
            "rock star",
            "concert",
            "pianist",
            "composer",
            "rapper",
            "jazz",
        ],
    ),
    ("kitchen", &["chef", "restaurant", "cooking", "kitchen"]),
    (
        "medicine",
        &[
            "doctor", "hospital", "surgeon", "medical", "nurse", "disease", "virus", "pandemic",
        ],
    ),
    (
        "politics",
        &[
            "president",
            "politic",
            "white house",
            "election",
            "government conspiracy",
            "journalist",
        ],
    ),
    (
        "money",
        &[
            "wall street",
            "billionaire",
            "stock",
            "business empire",
            "startup",
            "entrepreneur",
            "wealthy",
        ],
    ),
    (
        "true story",
        &[
            "true story",
            "real-life",
            "real life",
            "based on the true",
            "true events",
            "biograph",
        ],
    ),
    (
        "animals",
        &["dog ", "horse", "lion", "bear ", "wolf", "cat ", "animals"],
    ),
    (
        "small town",
        &[
            "small town",
            "village",
            "suburb",
            "neighborhood",
            "neighbour",
        ],
    ),
    (
        "road",
        &[
            "road trip",
            "journey across",
            "cross-country",
            "travels across",
        ],
    ),
    ("revenge", &["revenge", "vengeance", "avenge"]),
    (
        "kung fu",
        &["martial art", "kung fu", "ninja", "swordsm", "assassin"],
    ),
    (
        "toys",
        &[
            "princess",
            "fairy tale",
            "toys",
            "santa",
            "christmas",
            "elf ",
        ],
    ),
];

/// Anime in every catalog: its own ids, the genre, or animation made in Japan. The first country is
/// the one of the makers: a Pixar film also names Japan.
pub fn is_anime(title: &TitleSummary) -> bool {
    let has = |name: &str| title.genres.iter().any(|g| g.eq_ignore_ascii_case(name));
    ["kitsu:", "mal:", "anilist:", "anidb:"]
        .iter()
        .any(|prefix| title.id.starts_with(prefix))
        || has("anime")
        || (has("animation") && title.traits.countries.first().is_some_and(|c| c == "Japan"))
}

/// First year of `2011`, `2011-2019` and `since 2019`.
pub fn first_year(title: &TitleSummary) -> Option<u16> {
    let text = title.year.as_deref()?;
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .ok()
        .filter(|year| (1880..2200).contains(year))
}

pub struct Theme {
    pub id: &'static str,
    pub title: &'static str,
    pub kind: Option<MediaKind>,
    /// One of these genres, if there are any.
    genres: &'static [&'static str],
    not: &'static [&'static str],
    /// One of these ideas, if there are any.
    ideas: &'static [&'static str],
    pub special: Special,
}

/// Conditions that are neither genre nor idea.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    None,
    Anime,
    Classic,
    Nineties,
    /// This year and the one before.
    New,
    Short,
    Long,
    /// Well rated, but not on the first pages.
    Hidden,
    Acclaimed,
    /// Not made in the United States or Britain.
    World,
}

const fn theme(
    id: &'static str,
    title: &'static str,
    genres: &'static [&'static str],
    ideas: &'static [&'static str],
) -> Theme {
    Theme {
        id,
        title,
        kind: None,
        genres,
        not: &["Talk-Show", "Game-Show", "News"],
        ideas,
        special: Special::None,
    }
}

const fn special(id: &'static str, title: &'static str, special: Special) -> Theme {
    Theme {
        special,
        ..theme(id, title, &[], &[])
    }
}

const NO_CARTOONS: &[&str] = &["Animation", "Family", "Talk-Show", "Game-Show"];

pub const THEMES: &[Theme] = &[
    special("anime", "Anime", Special::Anime),
    Theme {
        kind: Some(MediaKind::Movie),
        ..special("anime-films", "Anime films", Special::Anime)
    },
    theme(
        "futuristic",
        "Futuristic worlds",
        &["Sci-Fi"],
        &["future", "machines", "dystopia", "space"],
    ),
    theme(
        "cyberpunk",
        "Robots, hackers and machines",
        &["Sci-Fi", "Action", "Thriller", "Animation"],
        &["machines"],
    ),
    theme("space", "Out in space", &["Sci-Fi"], &["space"]),
    theme(
        "after-the-end",
        "After the end of the world",
        &["Sci-Fi", "Horror", "Action", "Drama"],
        &["dystopia"],
    ),
    theme(
        "time",
        "Time loops and other worlds",
        &["Sci-Fi", "Fantasy", "Mystery", "Comedy"],
        &["time"],
    ),
    Theme {
        not: NO_CARTOONS,
        ..theme(
            "mind-bending",
            "Mind-bending",
            &["Mystery", "Sci-Fi", "Thriller"],
            &["mind"],
        )
    },
    theme(
        "heist",
        "Heists and cons",
        &["Crime", "Thriller", "Comedy", "Action"],
        &["heist"],
    ),
    Theme {
        not: NO_CARTOONS,
        ..theme(
            "detectives",
            "Detectives on the case",
            &["Crime", "Mystery"],
            &["detective"],
        )
    },
    theme("gangsters", "Gangsters and cartels", &["Crime"], &["gangs"]),
    theme(
        "spies",
        "Spies and secret agents",
        &["Action", "Thriller", "Comedy"],
        &["spies"],
    ),
    Theme {
        not: &["Comedy", "Animation", "Fantasy", "Sci-Fi"],
        ..theme(
            "courtroom",
            "In court and behind bars",
            &["Crime", "Drama"],
            &["court", "prison"],
        )
    },
    theme("war", "War stories", &["War", "History"], &["war"]),
    Theme {
        not: &["Crime", "Sci-Fi", "Comedy", "Reality-TV"],
        ..theme(
            "past",
            "Swords, crowns and empires",
            &["History", "Adventure", "Action", "Drama", "War"],
            &["history"],
        )
    },
    theme("magic", "Magic and dragons", &["Fantasy"], &["magic"]),
    theme(
        "heroes",
        "Superheroes",
        &["Action", "Adventure", "Animation"],
        &["heroes"],
    ),
    theme(
        "undead",
        "Vampires and zombies",
        &["Horror", "Fantasy", "Action"],
        &["undead"],
    ),
    theme("haunted", "Ghosts and demons", &["Horror"], &["haunted"]),
    Theme {
        not: &["Comedy", "Animation", "Crime", "Reality-TV"],
        ..theme(
            "survival",
            "Against nature",
            &["Adventure", "Drama", "Thriller", "Horror"],
            &["survival", "sea"],
        )
    },
    theme(
        "martial-arts",
        "Fists and swords",
        &["Action"],
        &["kung fu", "revenge"],
    ),
    theme(
        "growing-up",
        "Growing up",
        &["Drama", "Comedy", "Romance"],
        &["school"],
    ),
    Theme {
        not: &["Horror", "Crime", "War"],
        ..theme("love", "Love stories", &["Romance"], &["love"])
    },
    Theme {
        not: &["Horror", "Crime", "War", "Thriller"],
        ..theme(
            "feel-good",
            "Feel good",
            &["Comedy"],
            &["family", "love", "kitchen", "animals", "road"],
        )
    },
    theme(
        "true-stories",
        "Based on true events",
        &["Biography", "History"],
        &[],
    ),
    theme(
        "music",
        "Music and stage",
        &["Drama", "Music", "Biography", "Documentary", "Comedy"],
        &["music"],
    ),
    theme("sports", "On the field and in the ring", &["Sport"], &[]),
    theme(
        "power",
        "Power and money",
        &["Drama", "Thriller", "Crime"],
        &["politics", "money"],
    ),
    theme(
        "medical",
        "Doctors and outbreaks",
        &["Drama", "Thriller", "Sci-Fi"],
        &["medicine"],
    ),
    theme("family", "For the whole family", &["Family"], &[]),
    theme("documentaries", "Documentaries", &["Documentary"], &[]),
    theme("westerns", "Westerns", &["Western"], &[]),
    special("new", "New and talked about", Special::New),
    special("hidden", "Hidden gems", Special::Hidden),
    special("acclaimed", "Rated highest", Special::Acclaimed),
    special("world", "From around the world", Special::World),
    Theme {
        kind: Some(MediaKind::Movie),
        ..special("short", "Done in 95 minutes", Special::Short)
    },
    Theme {
        kind: Some(MediaKind::Movie),
        ..special("epic", "Long evenings", Special::Long)
    },
    special("nineties", "Back to the nineties", Special::Nineties),
    special("classics", "Classics", Special::Classic),
];

/// How a title is seen by the themes.
pub struct Facts<'a> {
    pub title: &'a TitleSummary,
    /// Indices into [`IDEAS`].
    pub ideas: &'a [usize],
    /// 0 to 1: rating, careful with missing ones.
    pub quality: f32,
    /// 0 to 1: place in the catalogs.
    pub popularity: f32,
    pub this_year: u16,
}

impl Theme {
    pub fn find(id: &str) -> Option<&'static Self> {
        THEMES.iter().find(|theme| theme.id == id)
    }

    /// How well a title belongs here, `None` if it does not.
    pub fn fit(&self, facts: &Facts<'_>) -> Option<f32> {
        let title = facts.title;
        let has = |names: &[&str]| {
            title
                .genres
                .iter()
                .filter(|g| names.iter().any(|n| n.eq_ignore_ascii_case(g)))
                .count()
        };
        if self.kind.is_some_and(|kind| kind != title.kind) || has(self.not) > 0 {
            return None;
        }
        let genres = has(self.genres);
        if !self.genres.is_empty() && genres == 0 {
            return None;
        }
        let ideas = facts
            .ideas
            .iter()
            .filter(|i| self.ideas.contains(&IDEAS[**i].0))
            .count();
        if !self.ideas.is_empty() && ideas == 0 {
            return None;
        }
        let year = first_year(title);
        let minutes = title.traits.minutes;
        let fits = match self.special {
            Special::None => true,
            Special::Anime => is_anime(title),
            Special::Classic => year.is_some_and(|y| y < 1985) && facts.quality > 0.55,
            Special::Nineties => {
                year.is_some_and(|y| (1990..2000).contains(&y)) && facts.quality > 0.45
            }
            Special::New => year.is_some_and(|y| y + 1 >= facts.this_year && y <= facts.this_year),
            Special::Short => minutes.is_some_and(|m| (60..=95).contains(&m)),
            Special::Long => minutes.is_some_and(|m| m >= 150),
            Special::Hidden => title.rating.is_some_and(|r| r >= 7.4) && facts.popularity < 0.35,
            Special::Acclaimed => title.rating.is_some_and(|r| r >= 8.3),
            Special::World => {
                let home = [
                    "United States",
                    "USA",
                    "United Kingdom",
                    "UK",
                    "Canada",
                    "Australia",
                ];
                let countries = &title.traits.countries;
                !countries.is_empty()
                    && countries.iter().all(|c| !home.contains(&c.as_str()))
                    && !is_anime(title)
            }
        };
        // More than one sign makes it certain.
        fits.then(|| 0.6 + 0.2 * (ideas.min(2) as f32) + 0.1 * (genres.min(2) as f32))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn a_film_with_money_from_japan_is_no_anime() {
        let film = |countries: &[&str]| {
            let film = serde_json::json!({ "id": "tt1", "kind": "movie", "name": "Up", "genres": ["Animation"] });
            let mut film: TitleSummary = serde_json::from_value(film).unwrap();
            film.traits.countries = countries.iter().map(|c| (*c).to_owned()).collect();
            film
        };
        assert!(is_anime(&film(&["Japan", "United States"])));
        assert!(!is_anime(&film(&["United States", "Japan"])));
    }

    #[test]
    fn themes_only_use_ideas_that_exist() {
        let ideas: HashSet<_> = IDEAS.iter().map(|(name, _)| *name).collect();
        let mut ids = HashSet::new();
        for theme in THEMES {
            assert!(ids.insert(theme.id), "{} twice", theme.id);
            for idea in theme.ideas {
                assert!(ideas.contains(idea), "{idea}");
            }
        }
    }
}
