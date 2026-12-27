//! `LibraryService` on temporary folders with fake metadata and player.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers are not covered by allow-unwrap-in-tests"
)]

mod fakes;
mod seafile;

use std::fs;
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use acheron_core::CoreError;
use acheron_core::media::{FileMatch, Focus, ImageSlot, LibraryFile, MediaKind, TitleImage};
use acheron_core::playback::PlaybackInput;
use acheron_core::ports::{Library as _, Store as _};
use tokio::sync::oneshot;

use fakes::{Fixture, title, wait_for, write};

use MediaKind::{Movie, Series};

fn to_title(kind: MediaKind, id: &str, season: Option<u32>, episode: Option<u32>) -> FileMatch {
    FileMatch {
        kind,
        title_id: Some(id.into()),
        season,
        episode,
        automatic: false,
    }
}

fn place(file: &LibraryFile) -> (Option<&str>, Option<u32>, Option<u32>) {
    (file.title_id.as_deref(), file.season, file.episode)
}

#[tokio::test]
async fn scan_finds_analyses_and_matches() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt1", "Über uns", "2019", &[]),
        title(Series, "tt2", "Dark", "2017", &[10, 8]),
    ]);
    f.add("Movies/Ueber.uns.2019.German.720p-GRP.mkv", 1);
    f.add("Movies/Unknown (2001).mkv", 2);
    f.add("Series/Dark (2017)/Season 01/Dark - S01E01.mkv", 3);
    f.add("Series/Dark (2017)/Season 01/Dark - S01E02.mkv", 4);

    let status = f.scan().await;
    assert_eq!(status.errors, Vec::<String>::new());
    assert_eq!(
        (status.added, status.files_seen, status.files_total),
        (4, 4, Some(4))
    );
    assert_eq!((status.unmatched, status.removed), (1, 0));
    assert!(status.started_at.is_some() && status.finished_at >= status.started_at);

    let movie = f.file("Ueber.uns.2019.German.720p-GRP.mkv").await;
    assert_eq!(place(&movie), (Some("tt1"), None, None));
    assert_eq!(movie.title_name.as_deref(), Some("Über uns"));
    assert_eq!(movie.title_poster.as_deref(), Some("poster of tt1"));
    assert_eq!((movie.folder.as_str(), movie.size_bytes), ("Movies", 1));
    // From the file itself, not from its name.
    assert_eq!(movie.resolution.as_deref(), Some("1080p"));
    assert_eq!(movie.duration_secs, Some(60.0));
    let episode = f.file("Dark (2017)/Season 01/Dark - S01E02.mkv").await;
    assert_eq!(place(&episode), (Some("tt2"), Some(1), Some(2)));

    // Unchanged files are left alone; only the unmatched title is searched again.
    let mut searches = f.metadata.searches.lock().unwrap().split_off(0);
    searches.sort();
    assert_eq!(
        searches,
        ["Dark", "Ueber uns", "Ueber uns 2019", "Unknown", "Über uns"]
    );
    let status = f.scan().await;
    assert_eq!(
        (status.added, status.files_seen, status.unmatched),
        (0, 4, 1)
    );
    assert_eq!(f.probe_count(), 4);
    assert_eq!(*f.metadata.searches.lock().unwrap(), ["Unknown"]);
    f.know([title(Movie, "tt3", "Unknown", "2001", &[])]);
    assert_eq!(f.scan().await.unmatched, 0);
}

#[tokio::test]
async fn skips_everything_that_is_no_finished_media_file() {
    let f = Fixture::new();
    for path in [
        "Film (2010)/Film (2010).mkv",
        "Film (2010)/Film (2010)-trailer.mkv",
        "Film (2010)/film-sample.mkv",
        "Film (2010)/Sample/film.mkv",
        "Film (2010)/Extras/making of.mkv",
        "Film (2010)/Featurettes/a.mkv",
        "Film (2010)/Film (2010).nfo",
        "Extras/Extras (2005).mkv",
        ".hidden.mkv",
        ".Trash-1000/deleted.mkv",
        "@eaDir/a.mkv",
        "_UNPACK_Film/film.mkv",
        "a.mkv.part",
        "b.mkv.!qB",
        "c.mkv.crdownload",
    ] {
        f.add(&format!("Movies/{path}"), 1);
    }
    f.add("Movies/empty.mkv", 0);
    write(&f.path("Movies/downloading.mkv"), 9, SystemTime::now());
    f.scan().await;
    assert_eq!(
        f.paths().await,
        ["Extras/Extras (2005).mkv", "Film (2010)/Film (2010).mkv"]
    );
}

#[tokio::test]
async fn moved_files_keep_id_and_match() {
    let f = Fixture::new();
    f.know([title(Movie, "tt1", "Film", "2010", &[])]);
    f.add("Movies/Film.2010.mkv", 1);
    f.add("Movies/Other.mkv", 2);
    f.scan().await;
    let before = f.file("Film.2010.mkv").await;

    f.rename("Movies/Film.2010.mkv", "Series/x/renamed.mkv");
    fs::remove_file(f.path("Movies/Other.mkv")).unwrap();
    f.add("Movies/New.mkv", 3);
    let status = f.scan().await;
    assert_eq!((status.added, status.removed), (1, 1));
    let after = f.file("x/renamed.mkv").await;
    assert_eq!(after.folder, "Series");
    assert_eq!(
        (after.id, after.added_at, place(&after)),
        (before.id, before.added_at, place(&before))
    );
    assert_eq!(f.paths().await, ["New.mkv", "x/renamed.mkv"]);
    assert_eq!(f.probe_count(), 3);
}

#[tokio::test]
async fn renaming_a_row_of_episodes_moves_each_of_them() {
    let f = Fixture::new();
    for n in 1..=3 {
        f.add(&format!("Series/Show S01E0{n}.mkv"), n);
    }
    f.scan().await;
    let first = f.file("Show S01E01.mkv").await.id;
    let second = f.file("Show S01E02.mkv").await.id;
    for n in (1..=3).rev() {
        f.rename(
            &format!("Series/Show S01E0{n}.mkv"),
            &format!("Series/Show S01E0{}.mkv", n + 1),
        );
    }
    let status = f.scan().await;
    assert_eq!((status.added, status.removed), (0, 0));
    assert_eq!(f.file("Show S01E02.mkv").await.id, first);
    let third = f.file("Show S01E03.mkv").await;
    assert_eq!((third.id, third.episode), (second, Some(3)));
    assert_eq!(f.probe_count(), 3);
}

#[tokio::test]
async fn replaced_files_are_analysed_again_and_keep_the_match() {
    let f = Fixture::new();
    f.know([title(Movie, "tt1", "Film", "2010", &[])]);
    f.add("Movies/Film (2010).mkv", 1);
    f.scan().await;
    let before = f.file("Film (2010).mkv").await;

    f.add("Movies/Film (2010).mkv", 2);
    f.scan().await;
    let after = f.file("Film (2010).mkv").await;
    assert_eq!((after.id, after.size_bytes), (before.id, 2));
    assert_eq!(place(&after), place(&before));
    assert_eq!(f.probe_count(), 2);

    // Being written right now: neither read nor removed.
    write(&f.path("Movies/Film (2010).mkv"), 3, SystemTime::now());
    assert_eq!(f.scan().await.removed, 0);
    assert_eq!(f.file("Film (2010).mkv").await, after);
}

#[tokio::test]
async fn an_unmounted_folder_loses_nothing() {
    let f = Fixture::new();
    f.add("Movies/a.mkv", 1);
    f.add("Series/b.mkv", 2);
    f.scan().await;

    // Not there at all, then an empty mount point.
    f.rename("Movies", "elsewhere");
    let status = f.scan().await;
    assert_eq!(status.removed, 0);
    assert_eq!(status.errors.len(), 1);
    assert!(status.errors[0].contains("\"Movies\" is not available"));
    fs::create_dir(f.path("Movies")).unwrap();
    // The other folder is still kept up to date.
    f.add("Series/c.mkv", 3);
    fs::remove_file(f.path("Series/b.mkv")).unwrap();
    let status = f.scan().await;
    assert_eq!(status.removed, 1);
    assert!(status.errors[0].contains("\"Movies\" is empty"));
    assert_eq!(f.paths().await, ["a.mkv", "c.mkv"]);

    fs::remove_dir(f.path("Movies")).unwrap();
    f.rename("elsewhere", "Movies");
    let status = f.scan().await;
    assert_eq!((status.added, status.errors.len()), (0, 0));
}

#[tokio::test]
async fn an_unreadable_subfolder_loses_nothing() {
    let f = Fixture::new();
    f.add("Movies/a.mkv", 1);
    f.add("Movies/locked/b.mkv", 2);
    f.scan().await;
    let locked = f.path("Movies/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Permissions do not stop root.
    let is_root = fs::read_dir(&locked).is_ok();
    let status = f.scan().await;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(status.removed, 0);
    assert_eq!(status.errors.is_empty(), is_root);
    assert_eq!(f.paths().await, ["a.mkv", "locked/b.mkv"]);
}

#[tokio::test]
async fn damaged_files_are_listed_and_tried_again() {
    let f = Fixture::new();
    f.add("Movies/broken 720p.mkv", 1);
    let status = f.scan().await;
    assert!(status.errors[0].contains("Movies/broken 720p.mkv"));
    let file = f.file("broken 720p.mkv").await;
    assert_eq!(file.resolution.as_deref(), Some("720p"));
    assert_eq!(file.duration_secs, None);
    f.scan().await;
    assert_eq!(f.probe_count(), 2);
}

#[tokio::test]
async fn an_id_in_the_name_wins() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt0000001", "Film", "2010", &[]),
        title(Movie, "tt0000002", "Something else", "1990", &[]),
    ]);
    f.add("Movies/Film (2010) {imdb-tt0000002}.mkv", 1);
    // Unknown ids fall back to the name.
    f.add("Movies/Film (2010) {imdb-tt0000009}.mkv", 2);
    f.scan().await;
    let ids: Vec<_> = f.files().await.into_iter().map(|f| f.title_id).collect();
    assert_eq!(
        ids,
        [Some("tt0000002".to_owned()), Some("tt0000001".to_owned())]
    );
}

#[tokio::test]
async fn continuous_episode_numbers_get_a_season() {
    let f = Fixture::new();
    f.know([title(Series, "tt1", "Title", "2010", &[12, 12])]);
    f.add("Series/[Group] Title - 05 (1080p) [ABCD].mkv", 1);
    f.add("Series/[Group] Title - 15 (1080p) [ABCD].mkv", 2);
    f.add("Series/[Group] Title - 99 (1080p) [ABCD].mkv", 3);
    f.scan().await;
    let files = f.files().await;
    let places: Vec<_> = files.iter().map(place).collect();
    assert_eq!(
        places,
        [
            (Some("tt1"), Some(1), Some(5)),
            (Some("tt1"), Some(2), Some(3)),
            (None, None, Some(99)),
        ]
    );
}

#[tokio::test]
async fn failing_metadata_is_reported_and_retried() {
    let f = Fixture::new();
    f.know([title(Movie, "tt1", "Film", "2010", &[])]);
    f.metadata.is_down.store(true, Ordering::SeqCst);
    f.add("Movies/Film (2010).mkv", 1);
    for n in 2..30 {
        f.add(&format!("Movies/Name{n} (2010).mkv"), n);
    }
    let status = f.scan().await;
    assert_eq!(status.unmatched, 29);
    assert_eq!(status.errors.len(), 1);
    assert!(status.errors[0].ends_with("The addon does not answer"));
    // Gives up early instead of waiting for 29 timeouts.
    assert!(f.metadata.searches.lock().unwrap().len() < 10);

    f.metadata.is_down.store(false, Ordering::SeqCst);
    let status = f.scan().await;
    assert_eq!((status.unmatched, status.errors.len()), (28, 0));
}

#[tokio::test]
async fn matches_by_hand_are_checked_and_stay() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt1", "Film", "2010", &[]),
        title(Series, "tt2", "Show", "2010", &[3]),
    ]);
    f.add("Movies/Film (2010).mkv", 1);
    f.scan().await;
    let id = f.file("Film (2010).mkv").await.id;

    let refused = [
        to_title(Series, "tt2", None, Some(1)),
        to_title(Series, "tt2", Some(1), Some(0)),
        to_title(Series, "tt2", Some(1), Some(400)),
        to_title(Series, "tt2", Some(7), Some(1)),
        to_title(Movie, "local:1", None, None),
    ];
    for new in refused {
        let result = f.library.set_match(id, new.clone()).await;
        assert!(matches!(result, Err(CoreError::Invalid(_))), "{new:?}");
    }
    let unknown = to_title(Movie, "tt9", None, None);
    for (file, new) in [(id, unknown.clone()), (uuid::Uuid::new_v4(), unknown)] {
        let result = f.library.set_match(file, new).await;
        assert!(matches!(result, Err(CoreError::NotFound(_))));
    }
    assert!(!f.file("Film (2010).mkv").await.match_locked);

    // Episode 4 is not listed yet, but may have just been released.
    let new = to_title(Series, "tt2", Some(1), Some(4));
    let matched = f.library.set_match(id, new).await.unwrap();
    assert_eq!(place(&matched), (Some("tt2"), Some(1), Some(4)));
    assert_eq!(matched.title_name.as_deref(), Some("Show"));
    assert!(matched.match_locked && matched.kind == Series);
    f.scan().await;
    assert_eq!(f.store.library_file(id).await.unwrap(), matched);

    // Removed by hand: a scan does not bring the match back.
    let none = FileMatch {
        kind: Movie,
        title_id: None,
        season: None,
        episode: None,
        automatic: false,
    };
    f.library.set_match(id, none).await.unwrap();
    assert_eq!(f.scan().await.unmatched, 1);
}

#[tokio::test]
async fn a_match_set_during_a_scan_survives_it() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt1", "Film", "2010", &[]),
        title(Movie, "tt2", "Other", "2010", &[]),
    ]);
    f.add("Movies/Film (2010).mkv", 1);
    f.scan().await;
    let id = f.file("Film (2010).mkv").await.id;

    let gate = f.player.gate.acquire_many(1000).await.unwrap();
    f.add("Movies/Film (2010).mkv", 2);
    f.library.start_scan().await.unwrap();
    wait_for(async || f.probe_count() == 2).await;
    let new = to_title(Movie, "tt2", None, None);
    f.library.set_match(id, new).await.unwrap();
    drop(gate);
    f.finished().await;
    let file = f.store.library_file(id).await.unwrap();
    assert_eq!((file.size_bytes, file.match_locked), (2, true));
    assert_eq!(file.title_id.as_deref(), Some("tt2"));
}

#[tokio::test]
async fn one_scan_at_a_time_with_few_probes_and_a_quick_stop() {
    let f = Fixture::new();
    for n in 1..=20 {
        f.add(&format!("Movies/{n}.mkv"), n);
    }
    let gate = f.player.gate.acquire_many(1000).await.unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let task = f.library.spawn(async move {
        let _ = stopped.await;
    });
    wait_for(async || f.probe_count() == 4).await;
    assert!(matches!(
        f.library.start_scan().await,
        Err(CoreError::Conflict(_))
    ));
    stop.send(()).unwrap();
    task.await.unwrap();
    assert!(!f.library.status().await.running);
    drop(gate);
    assert_eq!(f.player.most_running.load(Ordering::SeqCst), 4);
    assert_eq!(f.files().await.len(), 0);
}

#[tokio::test]
async fn shutdown_stops_a_scan_started_by_hand() {
    let f = Fixture::new();
    f.add("Movies/a.mkv", 1);
    let _gate = f.player.gate.acquire_many(1000).await.unwrap();
    f.library.start_scan().await.unwrap();
    wait_for(async || f.probe_count() == 1).await;
    f.library.spawn(std::future::ready(())).await.unwrap();
    assert_eq!(f.finished().await.files_seen, 0);
}

#[tokio::test]
async fn links_in_linked_folders_do_not_multiply() {
    let f = Fixture::new();
    f.add("Movies/c/a.mkv", 1);
    f.add("Movies/b/b.mkv", 1);
    for n in 0..3 {
        symlink(f.path("Movies/c"), f.path(&format!("Movies/b/{n}"))).unwrap();
        symlink(f.path("Movies/b"), f.path(&format!("Movies/{n}"))).unwrap();
    }
    f.scan().await;
    // Both files, three links to each folder, and nothing behind a second link.
    assert_eq!(f.paths().await.len(), 2 + 3 + 3);
}

#[tokio::test]
async fn resolve_stays_inside_the_folder() {
    let f = Fixture::new();
    f.add("Movies/a.mkv", 1);
    f.add("secret/s.mkv", 2);
    symlink(f.path("Movies/a.mkv"), f.path("Movies/inside.mkv")).unwrap();
    symlink(f.path("secret/s.mkv"), f.path("Movies/outside.mkv")).unwrap();
    symlink(f.path("secret"), f.path("Movies/dir")).unwrap();
    symlink(f.path("Movies"), f.path("Movies/loop")).unwrap();
    let status = f.scan().await;
    assert_eq!(f.paths().await, ["a.mkv", "inside.mkv"]);
    assert!(status.errors[0].contains("2 links that point outside"));

    let file = f.file("a.mkv").await;
    let resolve = |folder: &str, path: &str| {
        let file = LibraryFile {
            folder: folder.into(),
            path: path.into(),
            ..file.clone()
        };
        let library = f.library.clone();
        async move { library.resolve(&file).await }
    };
    let expected = PlaybackInput::File(f.path("Movies/a.mkv").canonicalize().unwrap());
    assert_eq!(resolve("Movies", "a.mkv").await.unwrap(), expected);
    assert_eq!(resolve("Movies", "inside.mkv").await.unwrap(), expected);
    let absolute = f.path("secret/s.mkv");
    for path in [
        "outside.mkv",
        "dir/s.mkv",
        "../secret/s.mkv",
        absolute.to_str().unwrap(),
        "missing.mkv",
        "",
    ] {
        let result = resolve("Movies", path).await;
        assert!(matches!(result, Err(CoreError::NotFound(_))), "{path}");
    }
    assert!(resolve("Unknown", "a.mkv").await.is_err());
    f.rename("Movies", "elsewhere");
    assert!(matches!(
        resolve("Movies", "a.mkv").await,
        Err(CoreError::Unavailable(_))
    ));
}

#[tokio::test]
async fn german_names_match_the_original_titles() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt0068646", "The Godfather", "1972", &[]),
        title(Movie, "tt0111161", "The Shawshank Redemption", "1994", &[]),
        title(Movie, "tt0095016", "Die Hard", "1988", &[]),
        title(Movie, "tt5", "Hard to Die", "1990", &[]),
        title(Series, "tt6468322", "Money Heist", "2017-2021", &[13, 9]),
        title(Series, "tt10048342", "The Queen's Gambit", "2020", &[7]),
    ]);
    f.translate("der pate", &["tt0068646"]);
    f.translate("die verurteilten", &["tt0111161"]);
    // The first result is wrong, the year tells.
    f.translate("stirb langsam", &["tt5", "tt0095016"]);
    f.translate("haus des geldes", &["tt6468322"]);
    f.translate("das damengambit", &["tt10048342"]);
    // A catalog finds something for almost everything.
    f.translate("urlaub kroatien", &["tt0068646"]);
    f.translate("hochzeit", &["tt0111161", "tt5"]);
    f.translate("kamera", &["tt10048342"]);

    f.add(
        "Movies/Der.Pate.1972.German.DL.1080p.BluRay.x264-GRP.mkv",
        1,
    );
    f.add("Movies/Die Verurteilten (1995).mkv", 2);
    f.add("Movies/Stirb.langsam.1988.German.720p.mkv", 3);
    f.add("Series/Haus des Geldes/Staffel 2/Folge 3.mkv", 4);
    f.add("Series/Das.Damengambit.S01E07.German.mkv", 5);
    f.add("Movies/Urlaub Kroatien.mkv", 6);
    f.add("Movies/Hochzeit (2016).mkv", 7);
    // One of the episodes does not exist, so it is another series.
    f.add("Series/Kamera/S01E01.mkv", 8);
    f.add("Series/Kamera/S01E08.mkv", 9);
    let status = f.scan().await;
    assert_eq!(status.errors, Vec::<String>::new());

    let files = f.files().await;
    let places: Vec<_> = files.iter().map(place).collect();
    assert_eq!(
        places,
        [
            (Some("tt0068646"), None, None),
            (Some("tt0111161"), None, None),
            (None, None, None),
            (Some("tt0095016"), None, None),
            (None, None, None),
            (Some("tt10048342"), Some(1), Some(7)),
            (Some("tt6468322"), Some(2), Some(3)),
            (None, Some(1), Some(1)),
            (None, Some(1), Some(8)),
        ]
    );
}

#[tokio::test]
async fn automatic_undoes_a_match_by_hand() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt1", "Film", "2010", &[]),
        title(Series, "tt2", "Show", "2010", &[3]),
    ]);
    f.add("Movies/Film (2010).mkv", 1);
    f.add("Movies/Unknown.mkv", 2);
    f.scan().await;
    let automatic = FileMatch {
        automatic: true,
        ..to_title(Series, "ignored", Some(9), Some(9))
    };
    let by_hand = to_title(Series, "tt2", Some(1), Some(2));

    let film = f.file("Film (2010).mkv").await;
    let unknown = f.file("Unknown.mkv").await;
    let mut locked = film.clone();
    for id in [film.id, unknown.id] {
        locked = f.library.set_match(id, by_hand.clone()).await.unwrap();
    }

    // Without an answer the match by hand stays.
    f.metadata.is_down.store(true, Ordering::SeqCst);
    let result = f.library.set_match(unknown.id, automatic.clone()).await;
    assert!(matches!(result, Err(CoreError::Upstream(_))));
    assert_eq!(f.file("Unknown.mkv").await, locked);
    f.metadata.is_down.store(false, Ordering::SeqCst);

    for before in [film, unknown] {
        let result = f.library.set_match(before.id, automatic.clone()).await;
        assert_eq!(result.unwrap(), before);
        assert_eq!(f.file(&before.path).await, before);
    }
    let result = f.library.set_match(uuid::Uuid::new_v4(), automatic).await;
    assert!(matches!(result, Err(CoreError::NotFound(_))));
}

#[tokio::test]
async fn automatic_during_a_scan_survives_it() {
    let f = Fixture::new();
    f.know([
        title(Movie, "tt1", "Film", "2010", &[]),
        title(Movie, "tt2", "Other", "2010", &[]),
    ]);
    f.add("Movies/Film (2010).mkv", 1);
    f.scan().await;
    let id = f.file("Film (2010).mkv").await.id;
    let by_hand = to_title(Movie, "tt2", None, None);
    f.library.set_match(id, by_hand.clone()).await.unwrap();

    let gate = f.player.gate.acquire_many(1000).await.unwrap();
    f.add("Movies/Film (2010).mkv", 2);
    f.library.start_scan().await.unwrap();
    wait_for(async || f.probe_count() == 2).await;
    let automatic = FileMatch {
        automatic: true,
        ..by_hand
    };
    f.library.set_match(id, automatic).await.unwrap();
    drop(gate);
    f.finished().await;
    let file = f.store.library_file(id).await.unwrap();
    assert_eq!((file.size_bytes, file.match_locked), (2, false));
    assert_eq!(file.title_id.as_deref(), Some("tt1"));
}

#[tokio::test]
async fn files_still_being_written_are_picked_up_by_follow_ups() {
    // Without regular scans, so that only follow-ups can find the file.
    let f = Fixture::with_interval(0);
    let library = f
        .library
        .clone()
        .with_follow_up_delay(Duration::from_millis(50));
    let started = async || library.status().await.started_at;
    write(&f.path("Movies/copied.mkv"), 1, SystemTime::now());

    library.start_scan().await.unwrap();
    f.finished().await;
    assert_eq!(f.paths().await, Vec::<String>::new());
    // Still growing: more than one follow-up.
    for _ in 0..2 {
        let last = started().await;
        wait_for(async || started().await != last).await;
    }
    f.add("Movies/copied.mkv", 2);
    wait_for(async || f.paths().await == ["copied.mkv"]).await;

    f.finished().await;
    let last = started().await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(started().await, last, "nothing is left to wait for");
}

#[tokio::test]
async fn regular_scans_follow_up_and_shutdown_ends_the_wait() {
    let f = Fixture::new();
    let library = f
        .library
        .clone()
        .with_follow_up_delay(Duration::from_millis(50));
    write(&f.path("Movies/copied.mkv"), 1, SystemTime::now());
    let (stop, stopped) = oneshot::channel::<()>();
    let task = library.spawn(async move {
        let _ = stopped.await;
    });
    wait_for(async || library.status().await.finished_at.is_some()).await;
    f.add("Movies/copied.mkv", 2);
    wait_for(async || f.paths().await == ["copied.mkv"]).await;
    stop.send(()).unwrap();
    task.await.unwrap();

    // By hand, waiting for its follow-up when the server stops.
    let f = Fixture::new();
    let library = f
        .library
        .clone()
        .with_follow_up_delay(Duration::from_millis(300));
    write(&f.path("Movies/copied.mkv"), 1, SystemTime::now());
    library.start_scan().await.unwrap();
    f.finished().await;
    library.spawn(std::future::ready(())).await.unwrap();
    let last = library.status().await.started_at;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(library.status().await.started_at, last);
}

#[tokio::test]
async fn no_scan_at_start_without_an_interval() {
    let f = Fixture::with_interval(0);
    f.add("Movies/a.mkv", 1);
    let task = f
        .library
        .spawn(tokio::time::sleep(Duration::from_millis(200)));
    task.await.unwrap();
    assert_eq!(f.library.status().await.started_at, None);
}

/// "Media" with a file of its own and a mounted disk below, matched by hand.
async fn with_mount() -> (Fixture, Vec<LibraryFile>) {
    let f = Fixture::new();
    f.know([title(Movie, "tt1", "Film", "2010", &[])]);
    f.add("Movies/local/a.mkv", 1);
    f.add("Movies/nas/films/b.mkv", 2);
    f.add("Movies/nas/c.mkv", 3);
    f.scan().await;
    let id = f.file("nas/films/b.mkv").await.id;
    let by_hand = to_title(Movie, "tt1", None, None);
    f.library.set_match(id, by_hand).await.unwrap();
    let before = f.files().await;
    (f, before)
}

#[tokio::test]
async fn an_unmounted_disk_inside_a_folder_loses_nothing() {
    let (f, before) = with_mount().await;
    f.rename("Movies/nas", "disk");
    fs::create_dir(f.path("Movies/nas")).unwrap();

    let status = f.scan().await;
    assert_eq!((status.removed, status.unmatched), (2, 1));
    assert_eq!(status.errors.len(), 1);
    assert!(status.errors[0].contains("\"nas\" in folder \"Movies\""));
    assert!(status.errors[0].contains("Missing files: 2"));
    // Hidden everywhere, also for playback.
    assert_eq!(f.paths().await, ["local/a.mkv"]);
    assert_eq!(f.store.title_files("tt1").await.unwrap().len(), 0);
    let missing = f.store.library_file(before[1].id).await;
    assert!(matches!(missing, Err(CoreError::NotFound(_))));

    // The message stays as long as the disk is away.
    let status = f.scan().await;
    assert_eq!((status.removed, status.errors.len()), (0, 1));

    fs::remove_dir(f.path("Movies/nas")).unwrap();
    f.rename("disk", "Movies/nas");
    let status = f.scan().await;
    assert_eq!((status.added, status.errors.len()), (0, 0));
    assert_eq!(f.files().await, before);
    assert_eq!(f.probe_count(), 3);
}

#[tokio::test]
async fn missing_files_are_recognised_at_another_place() {
    let (f, before) = with_mount().await;
    f.rename("Movies/nas", "disk");
    f.scan().await;
    f.rename("disk/films/b.mkv", "Series/moved.mkv");
    let status = f.scan().await;
    assert_eq!(status.added, 0);
    let moved = f.file("moved.mkv").await;
    let old = before.iter().find(|f| f.match_locked).unwrap();
    assert_eq!(moved.folder, "Series");
    assert_eq!(
        (moved.id, moved.added_at, place(&moved), moved.match_locked),
        (old.id, old.added_at, place(old), true)
    );
}

#[tokio::test]
async fn broken_links_lose_nothing_and_are_reported() {
    let f = Fixture::new();
    let library = f.library.clone().with_grace_period(Duration::ZERO);
    let scan = async || {
        library.start_scan().await.unwrap();
        f.finished().await
    };
    f.add("Movies/a.mkv", 1);
    f.add("Movies/.disk/b.mkv", 2);
    symlink(f.path("Movies/.disk"), f.path("Movies/link")).unwrap();
    scan().await;
    let before = f.files().await;
    assert_eq!(f.paths().await, ["a.mkv", "link/b.mkv"]);

    f.rename("Movies/.disk", "away");
    // Even after the grace period, because the link still announces the files.
    for _ in 0..3 {
        let status = scan().await;
        assert_eq!(status.errors.len(), 1);
        assert!(status.errors[0].contains("1 links without a target, for example \"link\""));
        assert_eq!(f.paths().await, ["a.mkv"]);
    }
    f.rename("away", "Movies/.disk");
    assert_eq!(scan().await.errors.len(), 0);
    assert_eq!(f.files().await, before);
}

#[tokio::test]
async fn deleted_files_are_forgotten_after_the_grace_period() {
    let (f, _) = with_mount().await;
    let stored = async || f.store.library_files_with_missing().await.unwrap().len();
    fs::remove_file(f.path("Movies/nas/c.mkv")).unwrap();
    // A single deleted file is nothing to report.
    assert_eq!(f.scan().await.errors.len(), 0);
    f.scan().await;
    assert_eq!(stored().await, 3);

    let impatient = f.library.clone().with_grace_period(Duration::ZERO);
    // Not while the folder cannot be checked completely.
    f.rename("Movies", "elsewhere");
    impatient.start_scan().await.unwrap();
    f.finished().await;
    assert_eq!(stored().await, 3);
    f.rename("elsewhere", "Movies");

    // Never at the first miss, however short the period is.
    fs::remove_file(f.path("Movies/local/a.mkv")).unwrap();
    impatient.start_scan().await.unwrap();
    f.finished().await;
    assert_eq!(stored().await, 2);
    impatient.start_scan().await.unwrap();
    f.finished().await;
    assert_eq!(stored().await, 1);
    assert_eq!(f.paths().await, ["nas/films/b.mkv"]);
}

#[tokio::test]
async fn the_first_scan_after_a_start_forgets_nothing() {
    let (f, _) = with_mount().await;
    fs::remove_file(f.path("Movies/nas/c.mkv")).unwrap();
    f.scan().await;
    let restarted = f.restarted().with_grace_period(Duration::ZERO);
    for expected in [3, 2] {
        restarted.start_scan().await.unwrap();
        wait_for(async || !restarted.status().await.running).await;
        let stored = f.store.library_files_with_missing().await.unwrap();
        assert_eq!(stored.len(), expected);
    }
}

#[tokio::test]
async fn titles_without_a_poster_get_pictures_of_their_video() {
    let f = Fixture::with_interval(0);
    f.add("Movies/Our Holiday.mkv", 1);
    f.add("Movies/broken.mkv", 2);
    let (stop, stopped) = oneshot::channel::<()>();
    let task = f.library.spawn(async move { drop(stopped.await) });
    f.scan().await;
    let id = f.file("Our Holiday.mkv").await.effective_title_id();
    wait_for(async || f.store.title_extra(&id).await.unwrap().images.len() == 2).await;
    let poster = f.store.title_image(&id, ImageSlot::Poster).await.unwrap();
    assert!(poster.automatic);
    assert_eq!(poster.bytes, b"9 Poster");
    assert_eq!(poster.focus, Some(Focus { x: 60, y: 20 }));
    let file = f.file("Our Holiday.mkv").await.id;
    wait_for(async || !f.store.scenes(&[file]).await.unwrap().is_empty()).await;
    let scenes = f.store.scenes(&[file]).await.unwrap().remove(0).scenes;
    assert_eq!(scenes.len(), 2);
    assert_eq!(f.store.scene_picture(file, 1).await.unwrap(), b"20 Scene");
    let broken = f.file("broken.mkv").await.effective_title_id();
    assert_eq!(f.store.title_extra(&broken).await.unwrap().images, []);

    // The picture of an older version is taken again, one that a person chose is not.
    let old = |automatic| TitleImage {
        automatic,
        revision: 1,
        bytes: b"old".to_vec(),
        ..poster.clone()
    };
    let background = ImageSlot::Background;
    f.store.remove_title_image(&id, background).await.unwrap();
    for (slot, automatic) in [(ImageSlot::Poster, false), (background, true)] {
        f.store
            .save_title_image(&id, slot, &old(automatic))
            .await
            .unwrap();
    }
    f.scan().await;
    wait_for(async || f.store.title_image(&id, background).await.unwrap().bytes == b"8 Background")
        .await;
    let kept = f.store.title_image(&id, ImageSlot::Poster).await.unwrap();
    assert_eq!(kept.bytes, b"old");
    drop(stop);
    task.await.unwrap();
}
