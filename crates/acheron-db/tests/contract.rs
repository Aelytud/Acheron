//! One suite for both stores. PostgreSQL runs when `ACHERON_TEST_DATABASE_URL` is set; every
//! test gets its own schema.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers are not covered by allow-unwrap-in-tests"
)]

use acheron_core::media::{
    FileScenes, Focus, ImageSlot, LOCAL_PREFIX, LibraryFile, MediaKind, Scene, TitleEdit,
    TitleImage, TitleSummary,
};
use acheron_core::ports::Store;
use acheron_core::user::{
    ApiToken, Opinion, Person, Preferences, Progress, SubtitleMode, Tier, TierList, TierTitle,
    person_key,
};
use acheron_core::{CoreError, CoreResult};
use acheron_db::{MIGRATIONS, MemoryStore, PostgresRbacStore, PostgresStore};
use chrono::{DateTime, Duration, TimeZone, Utc};
use kronos_rbac::{MemoryRbacStore, PermissionGroup, RbacStore};
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

struct TestSchema {
    admin: PgPool,
    pool: PgPool,
    name: String,
}

impl TestSchema {
    async fn create() -> Option<Self> {
        let url = std::env::var("ACHERON_TEST_DATABASE_URL").ok()?;
        let options: PgConnectOptions = url.parse().unwrap();
        let name = format!("test_{}", Uuid::new_v4().simple());
        let connect = |options| {
            PgPoolOptions::new()
                .max_connections(2)
                .connect_with(options)
        };
        let admin = connect(options.clone()).await.unwrap();
        sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {name}")))
            .execute(&admin)
            .await
            .unwrap();
        let pool = connect(options.options([("search_path", &name)]))
            .await
            .unwrap();
        MIGRATIONS.run(&pool).await.unwrap();
        Some(Self { admin, pool, name })
    }

    async fn drop(self) {
        self.pool.close().await;
        sqlx::query(AssertSqlSafe(format!("DROP SCHEMA {} CASCADE", self.name)))
            .execute(&self.admin)
            .await
            .unwrap();
    }
}

macro_rules! contract {
    ($($name:ident),+ $(,)?) => {
        mod memory {
            $(#[tokio::test]
            async fn $name() {
                super::$name(&super::MemoryStore::new()).await;
            })+
        }
        mod postgres {
            $(#[tokio::test]
            async fn $name() {
                let Some(schema) = super::TestSchema::create().await else { return };
                super::$name(&super::PostgresStore::new(schema.pool.clone())).await;
                schema.drop().await;
            })+
        }
    };
}

contract!(
    progress_round_trip_and_replace,
    progress_orders_and_limits,
    progress_ties_prefer_the_later_episode,
    progress_delete,
    hidden_titles_return_when_watched_again,
    watchlist,
    preferences,
    library_round_trip_and_replace,
    library_title_files,
    library_hides_missing_files,
    title_extras,
    scenes,
    opinions,
    folder_groups,
    people,
    tiers,
    tokens,
    token_scopes_round_trip,
);

/// Nanoseconds on purpose: both stores must cut them the same way.
fn at(minute: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap()
        + Duration::minutes(minute)
        + Duration::nanoseconds(123_456_789)
}

fn stored(time: DateTime<Utc>) -> DateTime<Utc> {
    time - Duration::nanoseconds(789)
}

fn episode(title: &str, season: u32, episode: u32, updated_at: DateTime<Utc>) -> Progress {
    Progress {
        title_id: title.into(),
        kind: MediaKind::Series,
        video_id: format!("{title}:{season}:{episode}"),
        season: Some(season),
        episode: Some(episode),
        name: "Größe & Glück".into(),
        episode_name: Some("Pilot".into()),
        poster: Some("https://img.example/p.jpg".into()),
        background: None,
        position_secs: 61.25,
        duration_secs: 2400.5,
        watched: false,
        binge_group: Some("1080p|web".into()),
        updated_at,
    }
}

fn videos(entries: &[Progress]) -> Vec<&str> {
    entries.iter().map(|p| p.video_id.as_str()).collect()
}

fn title(id: &str, name: &str) -> TitleSummary {
    TitleSummary {
        id: id.into(),
        kind: MediaKind::Movie,
        name: name.into(),
        poster: Some("https://img.example/p.jpg".into()),
        background: None,
        logo: None,
        description: Some("Text with \"quotes\"".into()),
        year: Some("2011-2019".into()),
        rating: Some(8.7),
        genres: vec!["Drama".into()],
        traits: acheron_core::media::Traits::default(),
    }
}

fn file(folder: &str, path: &str) -> LibraryFile {
    LibraryFile {
        id: Uuid::new_v4(),
        folder: folder.into(),
        path: path.into(),
        size_bytes: 5_000_000_000,
        // Before 2000, the epoch of PostgreSQL.
        modified_at: Utc.with_ymd_and_hms(1995, 1, 1, 0, 0, 0).unwrap()
            + Duration::nanoseconds(1_500),
        added_at: at(0),
        duration_secs: Some(5400.5),
        resolution: Some("1080p".into()),
        video_codec: Some("hevc".into()),
        audio_languages: vec!["de".into(), "en".into()],
        parsed_name: "Name".into(),
        parsed_year: Some(2019),
        kind: MediaKind::Series,
        season: Some(1),
        episode: Some(2),
        title_id: None,
        title_name: None,
        title_poster: None,
        match_locked: false,
        missing_since: None,
    }
}

fn token(name: &str, created_at: DateTime<Utc>, expires_at: Option<DateTime<Utc>>) -> ApiToken {
    ApiToken {
        id: Uuid::new_v4(),
        name: name.into(),
        token_prefix: format!("kt_{name}"),
        scopes: None,
        created_at,
        expires_at,
        last_used_at: None,
    }
}

fn is_not_found<T>(result: &CoreResult<T>) -> bool {
    matches!(result, Err(CoreError::NotFound(_)))
}

async fn progress_round_trip_and_replace(store: &dyn Store) {
    let mut entry = episode("tt1", 1, 1, at(10));
    store.save_progress("a", &entry).await.unwrap();
    entry.updated_at = stored(at(10));
    assert_eq!(
        store.title_progress("a", "tt1").await.unwrap(),
        [entry.clone()]
    );

    // Every field is replaced and the given time counts, even an older one.
    let replacement = Progress {
        kind: MediaKind::Movie,
        season: None,
        episode: None,
        name: "Other".into(),
        episode_name: None,
        poster: None,
        background: Some("b".into()),
        position_secs: 0.0,
        duration_secs: 1.0,
        watched: true,
        binge_group: None,
        updated_at: stored(at(5)),
        ..entry
    };
    store.save_progress("a", &replacement).await.unwrap();
    assert_eq!(
        store.title_progress("a", "tt1").await.unwrap(),
        [replacement]
    );
    assert_eq!(store.title_progress("b", "tt1").await.unwrap().len(), 0);
    assert_eq!(store.title_progress("a", "tt").await.unwrap().len(), 0);
}

async fn progress_orders_and_limits(store: &dyn Store) {
    for (title, number, minute) in [
        ("tt1", 1, 1),
        ("tt2", 1, 2),
        ("tt1", 2, 3),
        ("tt3", 1, 4),
        ("tt1", 3, 0),
    ] {
        store
            .save_progress("a", &episode(title, 1, number, at(minute)))
            .await
            .unwrap();
    }
    store
        .save_progress("b", &episode("tt9", 1, 1, at(9)))
        .await
        .unwrap();

    let recent = store.recent_progress("a", 10).await.unwrap();
    assert_eq!(videos(&recent), ["tt3:1:1", "tt1:1:2", "tt2:1:1"]);
    let recent = store.recent_progress("a", 2).await.unwrap();
    assert_eq!(videos(&recent), ["tt3:1:1", "tt1:1:2"]);
    assert_eq!(store.recent_progress("a", 0).await.unwrap().len(), 0);

    let page = store.history("a", None, 3).await.unwrap();
    assert_eq!(videos(&page), ["tt3:1:1", "tt1:1:2", "tt2:1:1"]);
    let next = store
        .history("a", Some(page[2].updated_at), 3)
        .await
        .unwrap();
    assert_eq!(videos(&next), ["tt1:1:1", "tt1:1:3"]);

    let title = store.title_progress("a", "tt1").await.unwrap();
    assert_eq!(videos(&title), ["tt1:1:2", "tt1:1:1", "tt1:1:3"]);
}

async fn progress_ties_prefer_the_later_episode(store: &dyn Store) {
    for (title, season, number) in [
        ("tt1", 1, 9),
        ("tt1", 2, 1),
        ("tt1", 1, 10),
        ("Tt0", 1, 1),
        ("tt0", 1, 1),
    ] {
        store
            .save_progress("a", &episode(title, season, number, at(0)))
            .await
            .unwrap();
    }
    let movie = Progress {
        season: None,
        episode: None,
        video_id: "tt5".into(),
        ..episode("tt5", 0, 0, at(0))
    };
    store.save_progress("a", &movie).await.unwrap();

    let recent = store.recent_progress("a", 10).await.unwrap();
    assert_eq!(videos(&recent), ["tt1:2:1", "Tt0:1:1", "tt0:1:1", "tt5"]);
    let history = store.history("a", None, 3).await.unwrap();
    assert_eq!(videos(&history), ["tt1:2:1", "tt1:1:10", "tt1:1:9"]);
}

async fn hidden_titles_return_when_watched_again(store: &dyn Store) {
    for user in ["a", "b"] {
        for (title, number, minute) in [("tt1", 1, 1), ("tt1", 2, 3), ("tt2", 1, 2)] {
            store
                .save_progress(user, &episode(title, 1, number, at(minute)))
                .await
                .unwrap();
        }
    }
    // Not newer than the newest entry: nothing is hidden. The same time hides.
    store.hide_from_continue("a", "tt1", at(2)).await.unwrap();
    let recent = store.recent_progress("a", 10).await.unwrap();
    assert_eq!(videos(&recent), ["tt1:1:2", "tt2:1:1"]);
    store.hide_from_continue("a", "tt1", at(3)).await.unwrap();
    let recent = store.recent_progress("a", 1).await.unwrap();
    assert_eq!(
        videos(&recent),
        ["tt2:1:1"],
        "the limit counts shown titles"
    );

    assert_eq!(store.title_progress("a", "tt1").await.unwrap().len(), 2);
    assert_eq!(store.history("a", None, 10).await.unwrap().len(), 3);
    assert_eq!(store.recent_progress("b", 10).await.unwrap().len(), 2);

    let again = episode("tt1", 1, 1, at(4));
    store.save_progress("a", &again).await.unwrap();
    let recent = store.recent_progress("a", 10).await.unwrap();
    assert_eq!(videos(&recent), ["tt1:1:1", "tt2:1:1"]);
}

async fn progress_delete(store: &dyn Store) {
    for user in ["a", "b"] {
        for (title, number) in [("tt1", 1), ("tt1", 2), ("tt2", 1)] {
            store
                .save_progress(user, &episode(title, 1, number, at(number.into())))
                .await
                .unwrap();
        }
    }
    store
        .delete_progress("a", "tt1", Some("tt1:1:1"))
        .await
        .unwrap();
    let left = store.history("a", None, 10).await.unwrap();
    assert_eq!(videos(&left), ["tt1:1:2", "tt2:1:1"]);

    store.delete_progress("a", "tt1", None).await.unwrap();
    let left = store.history("a", None, 10).await.unwrap();
    assert_eq!(videos(&left), ["tt2:1:1"]);
    assert_eq!(store.history("b", None, 10).await.unwrap().len(), 3);

    store.delete_progress("a", "tt1", None).await.unwrap();
    store.delete_progress("nobody", "tt1", None).await.unwrap();
}

async fn watchlist(store: &dyn Store) {
    let first = store
        .add_to_watchlist("a", &title("tt1", "One"))
        .await
        .unwrap();
    assert_eq!(first.title, title("tt1", "One"));
    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
    let second = store
        .add_to_watchlist("a", &title("tt2", "Two"))
        .await
        .unwrap();
    let again = store
        .add_to_watchlist("a", &title("tt1", "One, renamed"))
        .await
        .unwrap();
    assert_eq!(again.added_at, first.added_at);
    assert_eq!(again.title.name, "One, renamed");
    assert_eq!(
        store.watchlist("a").await.unwrap(),
        [second.clone(), again.clone()]
    );
    assert_eq!(store.watchlist("b").await.unwrap().len(), 0);

    store.remove_from_watchlist("b", "tt1").await.unwrap();
    store.remove_from_watchlist("a", "tt2").await.unwrap();
    store.remove_from_watchlist("a", "tt2").await.unwrap();
    assert_eq!(store.watchlist("a").await.unwrap(), [again]);
}

async fn preferences(store: &dyn Store) {
    assert_eq!(
        store.preferences("a").await.unwrap(),
        Preferences::default()
    );
    let mut prefs = Preferences {
        audio_languages: vec!["ja".into()],
        subtitle_languages: Vec::new(),
        subtitles: SubtitleMode::Always,
        autoplay_next: false,
        max_height: Some(720),
    };
    store.save_preferences("a", &prefs).await.unwrap();
    assert_eq!(store.preferences("a").await.unwrap(), prefs);
    prefs.max_height = None;
    store.save_preferences("a", &prefs).await.unwrap();
    assert_eq!(store.preferences("a").await.unwrap(), prefs);
    assert_eq!(
        store.preferences("b").await.unwrap(),
        Preferences::default()
    );
}

async fn library_round_trip_and_replace(store: &dyn Store) {
    let mut a = file("Series", "b/x.mkv");
    let b = file("Movies", "z.mkv");
    // Upper case sorts first in byte order, not in most database locales.
    let c = file("Series", "Z.mkv");
    for f in [&a, &b, &c] {
        store.upsert_library_file(f).await.unwrap();
    }
    a.added_at = stored(a.added_at);
    a.modified_at -= Duration::nanoseconds(500);
    assert_eq!(store.library_file(a.id).await.unwrap(), a);
    let ids = |files: &[LibraryFile]| files.iter().map(|f| f.id).collect::<Vec<_>>();
    assert_eq!(
        ids(&store.library_files().await.unwrap()),
        [b.id, c.id, a.id]
    );

    // Same place, new id.
    let replacement = LibraryFile {
        id: Uuid::new_v4(),
        duration_secs: None,
        resolution: None,
        video_codec: None,
        audio_languages: Vec::new(),
        parsed_year: None,
        season: None,
        episode: None,
        title_id: Some("tt1".into()),
        title_name: Some("One".into()),
        title_poster: Some("p".into()),
        match_locked: true,
        ..a.clone()
    };
    store.upsert_library_file(&replacement).await.unwrap();
    assert!(is_not_found(&store.library_file(a.id).await));
    assert_eq!(
        store.library_file(replacement.id).await.unwrap(),
        replacement
    );

    // Same id, new place.
    let moved = LibraryFile {
        folder: "Movies".into(),
        path: "a.mkv".into(),
        ..replacement
    };
    store.upsert_library_file(&moved).await.unwrap();
    assert_eq!(
        ids(&store.library_files().await.unwrap()),
        [moved.id, b.id, c.id]
    );

    store
        .remove_library_files(&[b.id, moved.id, Uuid::new_v4()])
        .await
        .unwrap();
    store.remove_library_files(&[]).await.unwrap();
    assert_eq!(ids(&store.library_files().await.unwrap()), [c.id]);
}

async fn library_title_files(store: &dyn Store) {
    let matched = |path: &str, season, episode| LibraryFile {
        title_id: Some("tt1".into()),
        season,
        episode,
        ..file("Series", path)
    };
    let files = [
        matched("4.mkv", None, None),
        matched("3.mkv", Some(2), Some(1)),
        matched("2.mkv", Some(1), Some(10)),
        matched("1.mkv", Some(1), Some(2)),
        matched("0.mkv", Some(2), Some(1)),
        file("Series", "unmatched.mkv"),
    ];
    for f in &files {
        store.upsert_library_file(f).await.unwrap();
    }
    let paths = |files: Vec<LibraryFile>| files.into_iter().map(|f| f.path).collect::<Vec<_>>();
    assert_eq!(
        paths(store.title_files("tt1").await.unwrap()),
        ["1.mkv", "2.mkv", "0.mkv", "3.mkv", "4.mkv"]
    );
    let local = |f: &LibraryFile| format!("{LOCAL_PREFIX}{}", f.id);
    assert_eq!(
        paths(store.title_files(&local(&files[5])).await.unwrap()),
        ["unmatched.mkv"]
    );
    assert_eq!(store.title_files(&local(&files[0])).await.unwrap().len(), 0);
    assert_eq!(store.title_files("local:x").await.unwrap().len(), 0);
}

async fn library_hides_missing_files(store: &dyn Store) {
    let matched = LibraryFile {
        title_id: Some("tt1".into()),
        match_locked: true,
        added_at: stored(at(0)),
        modified_at: stored(at(0)),
        ..file("Movies", "a.mkv")
    };
    let unmatched = file("Movies", "b.mkv");
    let present = file("Movies", "c.mkv");
    for f in [&matched, &unmatched, &present] {
        store.upsert_library_file(f).await.unwrap();
    }
    let ids = [matched.id, unmatched.id, Uuid::new_v4()];
    store.mark_library_files_missing(&ids, at(1)).await.unwrap();
    // The first date counts.
    store.mark_library_files_missing(&ids, at(9)).await.unwrap();

    let paths = |files: Vec<LibraryFile>| files.into_iter().map(|f| f.path).collect::<Vec<_>>();
    assert_eq!(paths(store.library_files().await.unwrap()), ["c.mkv"]);
    let local = format!("{LOCAL_PREFIX}{}", unmatched.id);
    for title in ["tt1", local.as_str()] {
        assert_eq!(store.title_files(title).await.unwrap().len(), 0);
    }
    for id in [matched.id, unmatched.id] {
        assert!(is_not_found(&store.library_file(id).await));
    }

    let all = store.library_files_with_missing().await.unwrap();
    let hidden = LibraryFile {
        missing_since: Some(stored(at(1))),
        ..matched.clone()
    };
    assert_eq!(all[0], hidden);
    assert_eq!(all[2].missing_since, None);
    assert_eq!(paths(all), ["a.mkv", "b.mkv", "c.mkv"]);

    // Stored as given, and back with everything it had.
    store.upsert_library_file(&hidden).await.unwrap();
    assert!(is_not_found(&store.library_file(matched.id).await));
    store.upsert_library_file(&matched).await.unwrap();
    assert_eq!(store.library_file(matched.id).await.unwrap(), matched);

    store.remove_library_files(&[unmatched.id]).await.unwrap();
    let all = store.library_files_with_missing().await.unwrap();
    assert_eq!(paths(all), ["a.mkv", "c.mkv"]);
}

async fn title_extras(store: &dyn Store) {
    let edit = TitleEdit {
        name: Some("Italy".into()),
        genres: vec!["Family".into()],
        ..TitleEdit::default()
    };
    let image = |automatic, bytes: &[u8]| TitleImage {
        content_type: "image/jpeg".into(),
        bytes: bytes.to_vec(),
        automatic,
        focus: automatic.then_some(Focus { x: 40, y: 25 }),
        revision: 2,
        updated_at: at(0),
    };
    let film = file("Movies", "a.mkv");
    store.upsert_library_file(&film).await.unwrap();
    let id = format!("local:{}", film.id);
    store.save_title_edit(&id, &edit).await.unwrap();
    store.save_title_edit("tt1", &edit).await.unwrap();
    let poster = ImageSlot::Poster;
    store
        .save_title_image(&id, poster, &image(true, b"scan"))
        .await
        .unwrap();
    store
        .save_title_image(&id, poster, &image(false, b"mine"))
        .await
        .unwrap();
    // A later scan does not take back what a person chose.
    store
        .save_title_image(&id, poster, &image(true, b"scan"))
        .await
        .unwrap();
    let kept = store.title_image(&id, poster).await.unwrap();
    assert_eq!(
        (kept.bytes.as_slice(), kept.automatic),
        (&b"mine"[..], false)
    );
    assert_eq!(kept.updated_at, stored(at(0)));
    assert!(is_not_found(
        &store.title_image(&id, ImageSlot::Background).await
    ));

    let extra = store.title_extra(&id).await.unwrap();
    assert_eq!(extra.edit, edit);
    assert_eq!((extra.images[0].focus, extra.images[0].revision), (None, 2));
    let background = ImageSlot::Background;
    store
        .save_title_image("tt2", background, &image(true, b"scan"))
        .await
        .unwrap();
    let info = store.title_extra("tt2").await.unwrap().images[0].clone();
    assert_eq!(info.focus, Some(Focus { x: 40, y: 25 }));
    store.remove_title_image("tt2", background).await.unwrap();
    assert_eq!(extra.images.len(), 1);
    let ids: Vec<_> = store
        .title_extras()
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.title_id)
        .collect();
    assert_eq!(ids, [id.as_str(), "tt1"]);
    store
        .save_title_edit("tt1", &TitleEdit::default())
        .await
        .unwrap();
    store.remove_library_files(&[film.id]).await.unwrap();
    assert_eq!(store.title_extras().await.unwrap(), []);
}

async fn scenes(store: &dyn Store) {
    let film = file("Movies", "scenes.mkv");
    store.upsert_library_file(&film).await.unwrap();
    let scenes = |count: usize| FileScenes {
        file_id: film.id,
        modified_at: at(0),
        scenes: (0..count)
            .map(|n| Scene {
                at_secs: n as f64 * 10.5,
                title: (n == 1).then(|| "At sea".into()),
            })
            .collect(),
    };
    let pictures: Vec<Vec<u8>> = (0..3).map(|n| vec![n]).collect();
    store.save_scenes(&scenes(3), &pictures).await.unwrap();
    let modified_at = stored(at(0));
    // A scan writes the file again; the scenes stay.
    store.upsert_library_file(&film).await.unwrap();
    assert_eq!(
        store.files_with_scenes().await.unwrap(),
        [(film.id, modified_at)]
    );
    let found = store.scenes(&[film.id, Uuid::new_v4()]).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].scenes, scenes(3).scenes);
    assert_eq!(store.scene_picture(film.id, 2).await.unwrap(), [2]);

    store.save_scenes(&scenes(0), &[]).await.unwrap();
    assert!(is_not_found(&store.scene_picture(film.id, 0).await));
    assert_eq!(store.scenes(&[film.id]).await.unwrap()[0].scenes, []);
    store.remove_library_files(&[film.id]).await.unwrap();
    assert_eq!(store.files_with_scenes().await.unwrap(), []);
}

async fn folder_groups(store: &dyn Store) {
    let names = |list: &[&str]| -> Vec<String> { list.iter().map(|&g| g.into()).collect() };
    let save = async |folder: &str, groups: &[&str]| {
        let groups = names(groups);
        store.save_folder_groups(folder, &groups).await.unwrap();
    };
    save("Media/B", &["club"]).await;
    save("Media/A", &["family", "club", "club"]).await;
    let pair = |folder: &str, group: &str| (folder.to_owned(), group.to_owned());
    assert_eq!(
        store.folder_groups().await.unwrap(),
        [
            pair("Media/A", "club"),
            pair("Media/A", "family"),
            pair("Media/B", "club")
        ]
    );
    let of = async |groups: &[&str]| store.folders_of(&names(groups)).await.unwrap();
    assert_eq!(of(&["club", "family"]).await, ["Media/A", "Media/B"]);
    assert_eq!(of(&["family"]).await, ["Media/A"]);
    assert_eq!(of(&["Club"]).await, Vec::<String>::new());
    assert_eq!(of(&[]).await, Vec::<String>::new());
    save("Media/A", &[]).await;
    assert_eq!(of(&["club", "family"]).await, ["Media/B"]);
}

async fn people(store: &dyn Store) {
    let person = |id: u128, name: &str| Person {
        id: Uuid::from_u128(id),
        name: name.into(),
        color: 2,
    };
    assert_eq!(store.people("anna").await.unwrap(), []);
    for id in 1..6 {
        let added = person(id, "Kim");
        store.save_person("anna", &added).await.unwrap();
    }
    let full = store.save_person("anna", &person(6, "Kim")).await;
    assert!(matches!(full, Err(CoreError::Conflict(_))));
    // The first one has a place of its own, and a full account can still be changed.
    store.save_person("anna", &person(0, "Me")).await.unwrap();
    store.save_person("anna", &person(3, "Alex")).await.unwrap();
    store.save_person("ben", &person(9, "Ben")).await.unwrap();
    let known = store.people("anna").await.unwrap();
    assert_eq!(known.len(), 6);
    assert!(known.contains(&person(3, "Alex")) && known.contains(&person(0, "Me")));

    let key = person_key("anna", Uuid::from_u128(3));
    for user in ["anna", &key] {
        let seen = episode("tt1", 1, 1, at(0));
        store.save_progress(user, &seen).await.unwrap();
    }
    store
        .remove_person("anna", Uuid::from_u128(3))
        .await
        .unwrap();
    assert_eq!(store.title_progress(&key, "tt1").await.unwrap(), []);
    assert_eq!(store.title_progress("anna", "tt1").await.unwrap().len(), 1);
    assert_eq!(store.people("anna").await.unwrap().len(), 5);
    assert_eq!(store.people("ben").await.unwrap().len(), 1);
    store.save_person("anna", &person(6, "Kim")).await.unwrap();
}

async fn tiers(store: &dyn Store) {
    for (user, title, number, minute) in [
        ("anna", "tt1", 1, 0),
        ("anna", "tt1", 2, 5),
        ("anna", "tt2", 1, 3),
        ("ben", "tt3", 1, 9),
    ] {
        let mut entry = episode(title, 1, number, at(minute));
        entry.watched = minute != 5;
        store.save_progress(user, &entry).await.unwrap();
    }
    store
        .hide_from_continue("anna", "tt1", at(8))
        .await
        .unwrap();
    let seen = store.seen_titles("anna").await.unwrap();
    let seen: Vec<_> = seen
        .iter()
        .map(|s| (s.latest.video_id.as_str(), s.watched))
        .collect();
    assert_eq!(seen, [("tt1:1:2", 1), ("tt2:1:1", 1)]);

    let placed = |id: &str, tier| TierTitle {
        id: id.into(),
        kind: MediaKind::Series,
        name: id.into(),
        poster: None,
        tier,
    };
    let titles = [placed("tt2", Tier::B), placed("tt1", Tier::S)];
    assert_eq!(store.tier_list("anna").await.unwrap(), TierList::default());
    store.save_tiers("anna", &titles).await.unwrap();
    let share = Uuid::from_u128(7);
    store
        .share_tiers("anna", Some(share), "Anna")
        .await
        .unwrap();
    store.save_tiers("anna", &titles[..1]).await.unwrap();
    let shared = store.shared_tiers(share).await.unwrap();
    assert_eq!(shared.titles, titles[..1]);
    assert_eq!(shared.owner_name, "Anna");
    assert_eq!(store.tier_list("anna").await.unwrap(), shared);
    store.share_tiers("anna", None, "").await.unwrap();
    let gone = store.shared_tiers(share).await;
    assert!(matches!(gone, Err(CoreError::NotFound(_))));
    assert_eq!(store.tier_list("anna").await.unwrap().titles, titles[..1]);
}

async fn opinions(store: &dyn Store) {
    let opinion = |id: &str, liked, minute| Opinion {
        title_id: id.into(),
        kind: MediaKind::Movie,
        liked,
        updated_at: at(minute),
    };
    store
        .save_opinion("anna", &opinion("a", true, 0))
        .await
        .unwrap();
    store
        .save_opinion("anna", &opinion("b", true, 1))
        .await
        .unwrap();
    store
        .save_opinion("anna", &opinion("a", false, 2))
        .await
        .unwrap();
    let found = store.opinions("anna").await.unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|o| (o.title_id.as_str(), o.liked))
        .collect();
    assert_eq!(found, [("a", false), ("b", true)]);
    assert_eq!(store.opinions("ben").await.unwrap(), []);
    store.remove_opinion("anna", "a").await.unwrap();
    assert_eq!(store.opinions("anna").await.unwrap().len(), 1);
}

async fn tokens(store: &dyn Store) {
    let principal = json!({ "subject": "a", "groups": ["users"] });
    let hour = Duration::hours(1);
    let valid = token("valid", at(1), Some(Utc::now() + hour));
    let forever = token("forever", at(2), None);
    let expired = token("expired", at(3), Some(Utc::now() - hour));
    for (t, hash) in [(&valid, "h1"), (&forever, "h2"), (&expired, "h3")] {
        store.create_token("a", t, hash, &principal).await.unwrap();
    }
    for (duplicate, hash) in [
        (token("same hash", at(4), None), "h1"),
        (valid.clone(), "h4"),
    ] {
        assert!(matches!(
            store.create_token("b", &duplicate, hash, &principal).await,
            Err(CoreError::Conflict(_))
        ));
    }

    let before = Utc::now() - Duration::seconds(1);
    assert_eq!(
        store.find_token("h1").await.unwrap(),
        Some(principal.clone())
    );
    assert_eq!(store.find_token("h2").await.unwrap(), Some(principal));
    assert_eq!(store.find_token("h3").await.unwrap(), None);
    assert_eq!(store.find_token("unknown").await.unwrap(), None);

    let listed = store.list_tokens("a").await.unwrap();
    let names: Vec<_> = listed.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["expired", "forever", "valid"]);
    assert_eq!(listed[1].created_at, stored(at(2)));
    assert_eq!(listed[0].last_used_at, None);
    assert!(listed[2].last_used_at.is_some_and(|used| used > before));
    assert_eq!(store.list_tokens("b").await.unwrap().len(), 0);

    assert!(is_not_found(&store.delete_token("b", valid.id).await));
    store.delete_token("a", valid.id).await.unwrap();
    assert!(is_not_found(&store.delete_token("a", valid.id).await));
    assert_eq!(store.find_token("h1").await.unwrap(), None);
    assert_eq!(store.list_tokens("a").await.unwrap().len(), 2);
}

/// No scopes means everything the owner may do, an empty list means nothing.
async fn token_scopes_round_trip(store: &dyn Store) {
    let scopes = [
        None,
        Some(Vec::new()),
        Some(vec!["media.watch".to_owned(), "library.read".to_owned()]),
    ];
    let mut expected = Vec::new();
    for (minute, scopes) in (0..).zip(scopes) {
        let created = ApiToken {
            scopes,
            ..token(&format!("t{minute}"), stored(at(minute)), None)
        };
        store
            .create_token("a", &created, &created.name, &json!({}))
            .await
            .unwrap();
        expected.insert(0, created);
    }
    assert_eq!(store.list_tokens("a").await.unwrap(), expected);
}

async fn rbac(store: &dyn RbacStore) {
    let group = |name: &str, permissions: &[&str]| PermissionGroup {
        name: name.into(),
        description: Some("Text".into()),
        permissions: permissions.iter().map(ToString::to_string).collect(),
        builtin: name == "grp-b",
        auto_discovered: false,
        updated_at: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
    };
    let b = group("grp-b", &["media.watch", "library.read"]);
    let mut a = group("grp-a", &[]);
    for g in [&b, &a] {
        assert_eq!(&store.upsert_group(g).await.unwrap(), g);
    }
    assert_eq!(store.list_groups().await.unwrap(), [a.clone(), b.clone()]);

    a.permissions.insert("system.read".into());
    a.description = None;
    store.upsert_group(&a).await.unwrap();
    assert_eq!(store.get_group("grp-a").await.unwrap(), Some(a));

    assert!(store.delete_group("grp-a").await.unwrap());
    assert!(!store.delete_group("grp-a").await.unwrap());
    assert_eq!(store.get_group("grp-a").await.unwrap(), None);
    assert_eq!(store.list_groups().await.unwrap(), [b]);
}

#[tokio::test]
async fn rbac_memory() {
    rbac(&MemoryRbacStore::new()).await;
}

#[tokio::test]
async fn rbac_postgres() {
    let Some(schema) = TestSchema::create().await else {
        return;
    };
    let store = PostgresRbacStore::new(schema.pool.clone());
    // The migrations bring the group for the files on the server.
    let seeded = store.get_group("grp-acheron-seafile").await.unwrap();
    let permissions: Vec<_> = seeded.unwrap().permissions.into_iter().collect();
    assert_eq!(permissions, ["library.read", "media.watch"]);
    assert!(store.delete_group("grp-acheron-seafile").await.unwrap());
    rbac(&store).await;
    schema.drop().await;
}

#[tokio::test]
async fn postgres_refuses_nul_characters_as_invalid() {
    let Some(schema) = TestSchema::create().await else {
        return;
    };
    let store = PostgresStore::new(schema.pool.clone());
    assert!(matches!(
        store.title_progress("a", "tt1\0").await,
        Err(CoreError::Invalid(_))
    ));
    schema.drop().await;
}
