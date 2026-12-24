use super::*;

/// Path, name, year, season, episode. A season or episode makes it a series.
type Row = (
    &'static str,
    &'static str,
    Option<u16>,
    Option<u32>,
    Option<u32>,
);

fn check(rows: &[Row]) {
    let mut wrong = Vec::new();
    for (path, name, year, season, episode) in rows {
        let parsed = parse(path);
        let first = &parsed.candidates[0];
        let kind = if season.is_some() || episode.is_some() {
            MediaKind::Series
        } else {
            MediaKind::Movie
        };
        let actual = (
            first.name.as_str(),
            first.year,
            parsed.season,
            parsed.episode,
            parsed.kind,
        );
        if actual != (*name, *year, *season, *episode, kind) {
            wrong.push(format!("{path}\n    {actual:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn movies() {
    check(&[
        ("Dune.mkv", "Dune", None, None, None),
        ("Dune (2021).mkv", "Dune", Some(2021), None, None),
        (
            "Dune (2021)/Dune (2021) - 2160p.mkv",
            "Dune",
            Some(2021),
            None,
            None,
        ),
        ("Dune [2021] [1080p].mkv", "Dune", Some(2021), None, None),
        (
            "The.Matrix.1999.1080p.BluRay.x264-GRP.mkv",
            "The Matrix",
            Some(1999),
            None,
            None,
        ),
        (
            "The_Matrix_1999_720p.mp4",
            "The Matrix",
            Some(1999),
            None,
            None,
        ),
        (
            "Titel.2019.German.DL.1080p.BluRay.x264-GRP.mkv",
            "Titel",
            Some(2019),
            None,
            None,
        ),
        (
            "Titel.German.2019.AC3.BDRip.x264-GRP.mkv",
            "Titel",
            Some(2019),
            None,
            None,
        ),
        (
            "Titel.German.DL.1080p.WEB.h264-GRP.mkv",
            "Titel",
            None,
            None,
            None,
        ),
        (
            "The.Good.German.2006.German.DL.1080p.mkv",
            "The Good German",
            Some(2006),
            None,
            None,
        ),
        (
            "The.Darjeeling.Limited.2007.720p.mkv",
            "The Darjeeling Limited",
            Some(2007),
            None,
            None,
        ),
        (
            "Film.2010.Directors.Cut.1080p.mkv",
            "Film",
            Some(2010),
            None,
            None,
        ),
        ("Mr. Robot.mkv", "Mr. Robot", None, None, None),
        (
            "Charlotte's Web (2006).mkv",
            "Charlotte's Web",
            Some(2006),
            None,
            None,
        ),
        (
            "Léon (1994) {imdb-tt0110413}.mkv",
            "Léon",
            Some(1994),
            None,
            None,
        ),
        ("Léon [tt0110413].mkv", "Léon", None, None, None),
        (
            "Film (2010) {tmdb-12345} {edition-Extended}.mkv",
            "Film",
            Some(2010),
            None,
            None,
        ),
        (
            "Film (Director's Cut) (2010).mkv",
            "Film",
            Some(2010),
            None,
            None,
        ),
        (
            "www.example.com - Film.2010.1080p.mkv",
            "Film",
            Some(2010),
            None,
            None,
        ),
        (
            "Star.Wars.Episode.4.1977.1080p.mkv",
            "Star Wars Episode 4",
            Some(1977),
            None,
            None,
        ),
        (
            "Toy Story - 3 (2010).mkv",
            "Toy Story - 3",
            Some(2010),
            None,
            None,
        ),
        ("Über uns (2018).mkv", "Über uns", Some(2018), None, None),
        (
            "千と千尋の神隠し (2001).mkv",
            "千と千尋の神隠し",
            Some(2001),
            None,
            None,
        ),
    ]);
}

#[test]
fn titles_that_are_numbers() {
    check(&[
        ("1917 (2019).mkv", "1917", Some(2019), None, None),
        ("1917.2019.German.1080p.mkv", "1917", Some(2019), None, None),
        ("1917.mkv", "1917", None, None, None),
        (
            "2012 (2009)/2012 (2009).mkv",
            "2012",
            Some(2009),
            None,
            None,
        ),
        ("2012.2009.1080p.BluRay.mkv", "2012", Some(2009), None, None),
        ("300 (2006).mkv", "300", Some(2006), None, None),
        (
            "Blade.Runner.2049.2017.1080p.mkv",
            "Blade Runner 2049",
            Some(2017),
            None,
            None,
        ),
        (
            "Blade Runner 2049.mkv",
            "Blade Runner 2049",
            None,
            None,
            None,
        ),
        (
            "Wonder Woman 1984 (2020).mkv",
            "Wonder Woman 1984",
            Some(2020),
            None,
            None,
        ),
        ("24/Season 01/24 - S01E03.mkv", "24", None, Some(1), Some(3)),
        ("The.100.S02E04.720p.mkv", "The 100", None, Some(2), Some(4)),
        (
            "1883 (2021)/Season 1/1883 - S01E01.mkv",
            "1883",
            Some(2021),
            Some(1),
            Some(1),
        ),
        ("9-1-1.S03E01.1080p.mkv", "9-1-1", None, Some(3), Some(1)),
    ]);
}

#[test]
fn poor_file_names_use_the_folder() {
    check(&[
        (
            "Film Name (2019)/grp-fn-1080p.mkv",
            "Film Name",
            Some(2019),
            None,
            None,
        ),
        (
            "Film.Name.2019.German.1080p-GRP/a8f3c9d2e1b4a5c6.mkv",
            "Film Name",
            Some(2019),
            None,
            None,
        ),
        ("Film Name/movie.mkv", "Film Name", None, None, None),
        ("Film Name/1080p.mkv", "Film Name", None, None, None),
        ("Movies/Dune.mkv", "Dune", None, None, None),
        (
            "Potter Collection (2001-2011)/Harry Potter.mkv",
            "Harry Potter",
            None,
            None,
            None,
        ),
        (
            "Show.S01E02.German.1080p-GRP/a8f3c9d2e1b4a5c6.mkv",
            "Show",
            None,
            Some(1),
            Some(2),
        ),
        (
            "Breaking.Bad.S02.German.1080p-GRP/tvs-bb-s02e03.mkv",
            "Breaking Bad",
            None,
            Some(2),
            Some(3),
        ),
        (
            "Show (2010)/S01E04.mkv",
            "Show",
            Some(2010),
            Some(1),
            Some(4),
        ),
        (
            "Show (2010)/Show S01E04.mkv",
            "Show",
            Some(2010),
            Some(1),
            Some(4),
        ),
    ]);
}

#[test]
fn series() {
    check(&[
        (
            "Series (2011)/Season 01/Series - S01E02 - Name.mkv",
            "Series",
            Some(2011),
            Some(1),
            Some(2),
        ),
        (
            "Series (2011-2019)/Season 8/Series - S08E06.mkv",
            "Series",
            Some(2011),
            Some(8),
            Some(6),
        ),
        (
            "Series.S01E02.1080p.WEB.H264-GRP.mkv",
            "Series",
            None,
            Some(1),
            Some(2),
        ),
        (
            "Series.2011.S01E02.1080p.mkv",
            "Series",
            Some(2011),
            Some(1),
            Some(2),
        ),
        ("series.s01.e02.mkv", "series", None, Some(1), Some(2)),
        ("Series 1x02 Name.mkv", "Series", None, Some(1), Some(2)),
        (
            "Series - 1x02-03 - Name.mkv",
            "Series",
            None,
            Some(1),
            Some(2),
        ),
        ("Series S01E01E02.mkv", "Series", None, Some(1), Some(1)),
        ("Series S01E01-E02.mkv", "Series", None, Some(1), Some(1)),
        ("Series S2019E10.mkv", "Series", None, Some(2019), Some(10)),
        (
            "Series/Specials/Series - S00E03.mkv",
            "Series",
            None,
            Some(0),
            Some(3),
        ),
        (
            "Show/Specials/03 - Making of.mkv",
            "Show",
            None,
            Some(0),
            Some(3),
        ),
        (
            "Show/Season 01/01 - Pilot.mkv",
            "Show",
            None,
            Some(1),
            Some(1),
        ),
        (
            "Show/Season 01/102 - Second.mkv",
            "Show",
            None,
            Some(1),
            Some(2),
        ),
        (
            "Series/Season 02/Series 05.mkv",
            "Series",
            None,
            Some(2),
            Some(5),
        ),
        ("Show/Series 3/Show 07.mkv", "Show", None, Some(3), Some(7)),
        ("Show/S03/e07.mkv", "Show", None, Some(3), Some(7)),
        ("Serien/Series.S01E02.mkv", "Series", None, Some(1), Some(2)),
        (
            "The Office (US)/Season 1/The Office (US) - S01E01.mkv",
            "The Office (US)",
            None,
            Some(1),
            Some(1),
        ),
        (
            "Series Season 2 Episode 4.mkv",
            "Series",
            None,
            Some(2),
            Some(4),
        ),
    ]);
    // A daily show is a series without a known episode.
    let daily = parse("Show.2023.05.14.720p.mkv");
    assert_eq!(daily.kind, MediaKind::Series);
    assert_eq!(daily.episode, None);
}

#[test]
fn german_series() {
    check(&[
        ("Dark/Staffel 1/Folge 3.mkv", "Dark", None, Some(1), Some(3)),
        (
            "Dark/Staffel 1/Folge 3 - Name.mkv",
            "Dark",
            None,
            Some(1),
            Some(3),
        ),
        (
            "Dark/1. Staffel/03 Name.mkv",
            "Dark",
            None,
            Some(1),
            Some(3),
        ),
        ("Dark Staffel 2 Folge 4.mkv", "Dark", None, Some(2), Some(4)),
        (
            "Dark.S01E03.German.DL.1080p.WEB.x264-GRP.mkv",
            "Dark",
            None,
            Some(1),
            Some(3),
        ),
        (
            "Dark.S01.German.1080p.WEB-GRP/dark.s01e03.mkv",
            "Dark",
            None,
            Some(1),
            Some(3),
        ),
        ("Dark/Folge 3.mkv", "Dark", None, None, Some(3)),
        (
            "Dark.German.S01E03.1080p.mkv",
            "Dark",
            None,
            Some(1),
            Some(3),
        ),
    ]);
}

#[test]
fn anime() {
    check(&[
        (
            "[Group] Title - 05 (1080p) [ABCD].mkv",
            "Title",
            None,
            None,
            Some(5),
        ),
        (
            "[Group] Title - 05v2 [1080p][ABCD1234].mkv",
            "Title",
            None,
            None,
            Some(5),
        ),
        (
            "[Group]_Title_Two_-_05_(720p)_[ABCD].mkv",
            "Title Two",
            None,
            None,
            Some(5),
        ),
        ("[Group] Title 05 [1080p].mkv", "Title", None, None, Some(5)),
        (
            "[Group] Mob Psycho 100 [1080p].mkv",
            "Mob Psycho 100",
            None,
            None,
            None,
        ),
        (
            "[Group] Mob Psycho 100 - 03 [1080p].mkv",
            "Mob Psycho 100",
            None,
            None,
            Some(3),
        ),
        ("Title S2 - 03.mkv", "Title", None, Some(2), Some(3)),
        (
            "[Group] Title S2 - 03 (1080p).mkv",
            "Title",
            None,
            Some(2),
            Some(3),
        ),
        ("Title 2nd Season - 03.mkv", "Title", None, Some(2), Some(3)),
        ("Title Season 2 - 03.mkv", "Title", None, Some(2), Some(3)),
        (
            "One Piece/One Piece - 1015.mkv",
            "One Piece",
            None,
            None,
            Some(1015),
        ),
        (
            "[Group] Title - S01E05 [1080p].mkv",
            "Title",
            None,
            Some(1),
            Some(5),
        ),
    ]);
}

#[test]
fn ids() {
    for (path, id) in [
        ("Film (2010) {imdb-tt1234567}/Film.mkv", Some("tt1234567")),
        ("Film [tt12345678].mkv", Some("tt12345678")),
        ("Film.tt1234567.1080p.mkv", Some("tt1234567")),
        ("Film [imdbid-tt1234567].mkv", Some("tt1234567")),
        (
            "Series {imdb-tt7654321}/Season 1/S01E01.mkv",
            Some("tt7654321"),
        ),
        ("Butt1234567.mkv", None),
        ("Film tt12.mkv", None),
    ] {
        assert_eq!(parse(path).imdb_id.as_deref(), id, "{path}");
    }
}

#[test]
fn resolutions() {
    for (path, expected) in [
        ("Film.2010.1080p.mkv", Some("1080p")),
        ("Film.2010.1080i.mkv", Some("1080p")),
        ("Film_720p_x264.mkv", Some("720p")),
        ("Film.2010.UHD.BluRay.mkv", Some("2160p")),
        ("Film (2010) 4K/Film.mkv", Some("2160p")),
        ("Film (2010).mkv", None),
    ] {
        assert_eq!(parse(path).resolution.as_deref(), expected, "{path}");
    }
}

#[test]
fn alternatives() {
    let names = |path: &str| -> Vec<(String, Option<u16>)> {
        parse(path)
            .candidates
            .into_iter()
            .map(|c| (c.name, c.year))
            .collect()
    };
    assert_eq!(
        names("Wonder.Woman.1984.1080p.mkv"),
        [
            ("Wonder Woman".into(), Some(1984)),
            ("Wonder Woman 1984".into(), None)
        ]
    );
    assert_eq!(
        names("The.Office.US.S01E01.mkv"),
        [("The Office US".into(), None), ("The Office".into(), None)]
    );
    assert_eq!(
        names("Ueber.uns.2019.German.mkv")[..2],
        [
            ("Ueber uns".into(), Some(2019)),
            ("Ueber uns 2019".into(), None)
        ]
    );
    assert!(names("Ueber.uns.2019.German.mkv").contains(&("Über uns".into(), Some(2019))));
    assert_eq!(names("Blue.2019.mkv").len(), 2);
    // Which version is meant cannot be known.
    assert_eq!(
        names("The.Office.UK.S01E01.mkv"),
        [("The Office UK".into(), None)]
    );
    assert_eq!(
        names("Downloads/Staffel 1/Dark.S01E01.mkv"),
        [("Dark".into(), None)]
    );
}

#[test]
fn paths_without_a_title() {
    for path in [
        "Downloads/Staffel 1/Folge 3.mkv",
        "S01E01.mkv",
        "Movies/1080p.mkv",
    ] {
        assert!(!parse(path).is_named, "{path}");
    }
    assert!(parse("Dark/Staffel 1/Folge 3.mkv").is_named);
}

#[test]
fn odd_names_do_not_fail() {
    for path in [
        "",
        "/",
        ".mkv",
        "[].mkv",
        "[Group].mkv",
        "é[.mkv",
        "(((.mkv",
        "- - -.mkv",
        "S01E01.mkv",
        "ß/ß.mkv",
    ] {
        assert!(!parse(path).candidates.is_empty(), "{path}");
    }
}
