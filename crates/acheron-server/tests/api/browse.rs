use acheron_core::media::MediaKind;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::{ANNA, As, BEN, TestApp, WATCH};

fn row_ids(home: &Value) -> Vec<&str> {
    let rows = home["rows"].as_array().unwrap();
    rows.iter().map(|r| r["id"].as_str().unwrap()).collect()
}

async fn watch(app: &TestApp, title: &str, kind: &str, video: &str, position: f64) {
    let session = app
        .post(
            ANNA,
            "/playback",
            json!({ "kind": kind, "titleId": title, "videoId": video }),
        )
        .await
        .ok();
    let id = session["id"].as_str().unwrap();
    app.post(
        ANNA,
        &format!("/playback/{id}/progress"),
        json!({ "positionSecs": position, "durationSecs": 1000, "paused": false }),
    )
    .await
    .ok();
}

#[tokio::test]
async fn a_new_person_sees_the_catalogs_and_a_banner() {
    let app = TestApp::new().await;
    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(row_ids(&home), ["movies", "series"]);
    assert_eq!(home["rows"][0]["title"], "Popular movies");
    assert_eq!(home["rows"][0]["style"], "poster");
    assert_eq!(home["rows"][0]["catalogId"], "movies");
    assert_eq!(home["rows"][0]["progress"], json!([]));
    assert_eq!(home["heroes"][0]["id"], "tt1");
}

#[tokio::test]
async fn home_continues_with_unfinished_and_next_episodes() {
    let app = TestApp::new().await;
    watch(&app, "tt1", "movie", "tt1", 400.0).await;
    watch(&app, "tt2", "series", "tt2:1:2", 950.0).await;

    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(row_ids(&home)[0], "continue");
    let row = &home["rows"][0];
    assert_eq!(row["style"], "progress");
    assert_eq!(row["catalogId"], Value::Null);
    let progress = row["progress"].as_array().unwrap();
    assert_eq!(progress.len(), 2);
    assert_eq!(progress[0]["videoId"], "tt2:2:1");
    assert_eq!(progress[0]["positionSecs"], 0.0);
    assert_eq!(progress[0]["episodeName"], "Part 1");
    assert_eq!(progress[1]["videoId"], "tt1");
    assert_eq!(progress[1]["positionSecs"], 400.0);

    let of_ben = app.get(BEN, "/home").await.ok();
    assert!(!row_ids(&of_ben).contains(&"continue"));
}

#[tokio::test]
async fn a_title_taken_out_of_continue_returns_when_watched_again() {
    let app = TestApp::new().await;
    watch(&app, "tt1", "movie", "tt1", 400.0).await;
    watch(&app, "tt2", "series", "tt2:1:1", 950.0).await;
    let reply = app.delete(ANNA, "/home/continue/tt2").await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);

    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(home["rows"][0]["progress"].as_array().unwrap().len(), 1);
    assert_eq!(home["rows"][0]["progress"][0]["titleId"], "tt1");
    let title = app.get(ANNA, "/titles/series/tt2").await.ok();
    assert_eq!(title["progress"][0]["watched"], true);
    assert_eq!(title["next"]["videoId"], "tt2:1:2");

    watch(&app, "tt2", "series", "tt2:1:2", 300.0).await;
    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(home["rows"][0]["progress"][0]["videoId"], "tt2:1:2");
}

#[tokio::test]
async fn home_hides_accidental_starts_and_finished_titles() {
    let app = TestApp::new().await;
    watch(&app, "tt1", "movie", "tt1", 30.0).await;
    // The episode after it is not released yet.
    watch(&app, "tt2", "series", "tt2:2:1", 990.0).await;
    let home = app.get(ANNA, "/home").await.ok();
    assert!(!row_ids(&home).contains(&"continue"));
}

#[tokio::test]
async fn a_broken_catalog_costs_only_its_row() {
    let app = TestApp::new().await;
    *app.metadata.broken_catalog.lock().unwrap() = Some("movies".into());
    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(row_ids(&home), ["series"]);
    assert_eq!(home["heroes"][0]["id"], "tt2");
}

#[tokio::test]
async fn home_works_without_metadata() {
    let app = TestApp::new().await;
    app.add_file(None, MediaKind::Movie, "holiday.mkv").await;
    app.put(ANNA, "/watchlist/movie/tt1", Value::Null)
        .await
        .ok();
    watch(&app, "tt1", "movie", "tt1", 400.0).await;
    *app.metadata.down.lock().unwrap() = true;

    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(row_ids(&home), ["continue", "watchlist", "library"]);
    assert_eq!(home["heroes"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn home_does_not_wait_for_slow_title_data() {
    let app = TestApp::new().await;
    watch(&app, "tt2", "series", "tt2:1:2", 950.0).await;
    *app.metadata.silent.lock().unwrap() = true;
    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(row_ids(&home), ["movies", "series"]);
}

#[tokio::test]
async fn the_library_row_has_one_poster_per_title_and_needs_the_permission() {
    let app = TestApp::new().await;
    app.add_file(Some("tt1"), MediaKind::Movie, "movie-1080.mkv")
        .await;
    app.add_file(Some("tt1"), MediaKind::Movie, "movie-2160.mkv")
        .await;
    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(home["rows"][0]["id"], "library");
    assert_eq!(home["rows"][0]["items"].as_array().unwrap().len(), 1);

    let home = app.get(As::User("guest", WATCH), "/home").await.ok();
    assert!(!row_ids(&home).contains(&"library"));
}

#[tokio::test]
async fn catalogs_are_paged() {
    let app = TestApp::new().await;
    let list = app.get(ANNA, "/catalogs").await.ok();
    assert_eq!(list["items"].as_array().unwrap().len(), 3);
    let page = app.get(ANNA, "/catalogs/movies").await.ok();
    assert_eq!(page["nextSkip"], 1);
    let page = app.get(ANNA, "/catalogs/movies?skip=1").await.ok();
    assert_eq!(page, json!({ "items": [], "nextSkip": null }));

    let unknown = app.get(ANNA, "/catalogs/nope").await;
    assert_eq!(unknown.code(), "not_found");
    let far = app.get(ANNA, "/catalogs/movies?skip=100001").await;
    assert_eq!(far.code(), "validation_failed");
    let text = app.get(ANNA, "/catalogs/movies?skip=x").await;
    assert_eq!(text.code(), "invalid_query");
}

#[tokio::test]
async fn search_puts_the_library_first_without_duplicates() {
    let app = TestApp::new().await;
    app.add_file(Some("tt2"), MediaKind::Series, "s1e1.mkv")
        .await;
    let found = app.get(ANNA, "/search?q=the").await.ok();
    let items = found["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], "tt2");
    // Data of the addon, not of the file.
    assert_eq!(items[0]["name"], "The Series");

    *app.metadata.down.lock().unwrap() = true;
    let found = app.get(ANNA, "/search?q=title").await.ok();
    assert_eq!(found["items"][0]["id"], "tt2");
    let failed = app.get(ANNA, "/search?q=other").await;
    assert_eq!(failed.status, StatusCode::BAD_GATEWAY);
    assert_eq!(failed.code(), "upstream_error");
}

#[tokio::test]
async fn search_limits_the_text() {
    let app = TestApp::new().await;
    for q in ["", "%20", &"x".repeat(101)] {
        let reply = app.get(ANNA, &format!("/search?q={q}")).await;
        assert_eq!(reply.code(), "validation_failed");
    }
}

#[tokio::test]
async fn a_title_page_has_the_state_of_the_person() {
    let app = TestApp::new().await;
    app.add_file(Some("tt2"), MediaKind::Series, "s1e1.mkv")
        .await;
    app.put(ANNA, "/watchlist/series/tt2", Value::Null)
        .await
        .ok();
    watch(&app, "tt2", "series", "tt2:1:1", 950.0).await;

    let title = app.get(ANNA, "/titles/series/tt2").await.ok();
    assert_eq!(title["name"], "The Series");
    assert_eq!(title["inWatchlist"], true);
    assert_eq!(title["progress"][0]["watched"], true);
    assert_eq!(
        title["next"],
        json!({ "videoId": "tt2:1:2", "season": 1, "episode": 2, "positionSecs": 0.0 })
    );
    assert_eq!(title["libraryVideoIds"], json!(["tt2:1:1"]));

    let other = app
        .get(As::User("guest", WATCH), "/titles/series/tt2")
        .await
        .ok();
    assert_eq!(other["inWatchlist"], false);
    assert_eq!(other["progress"], json!([]));
    assert_eq!(other["next"]["videoId"], "tt2:1:1");
    assert_eq!(other["libraryVideoIds"], json!([]));
}

#[tokio::test]
async fn unknown_titles_and_kinds_are_errors() {
    let app = TestApp::new().await;
    assert_eq!(app.get(ANNA, "/titles/movie/tt9").await.code(), "not_found");
    assert_eq!(
        app.get(ANNA, "/titles/book/tt1").await.code(),
        "invalid_path"
    );
    let long = format!("/titles/movie/{}", "x".repeat(201));
    assert_eq!(app.get(ANNA, &long).await.code(), "validation_failed");
}

#[tokio::test]
async fn a_local_title_is_made_of_its_file_and_needs_the_permission() {
    let app = TestApp::new().await;
    let file = app
        .add_file(None, MediaKind::Movie, "secret/holiday.mkv")
        .await;
    let path = format!("/titles/movie/local:{}", file.id);
    let title = app.get(ANNA, &path).await;
    assert!(!title.text.contains("secret/"));
    let title = title.ok();
    assert_eq!(title["name"], "Holiday Video");
    assert_eq!(title["next"]["videoId"], format!("local:{}", file.id));

    let guest = app.get(As::User("guest", WATCH), &path).await;
    assert_eq!(guest.status, StatusCode::FORBIDDEN);
    let unknown = app.get(ANNA, "/titles/movie/local:nonsense").await;
    assert_eq!(unknown.code(), "not_found");
}

#[tokio::test]
async fn library_titles_survive_an_outage_of_the_catalogs() {
    let app = TestApp::new().await;
    app.add_file(Some("tt2"), MediaKind::Series, "s1e1.mkv")
        .await;
    *app.metadata.down.lock().unwrap() = true;
    let title = app.get(ANNA, "/titles/series/tt2").await.ok();
    assert_eq!(title["name"], "The Title");
    assert_eq!(title["episodes"][0]["videoId"], "tt2:1:1");
    let other = app.get(ANNA, "/titles/movie/tt1").await;
    assert_eq!(other.code(), "upstream_error");
}

#[tokio::test]
async fn streams_list_the_library_first() {
    let app = TestApp::new().await;
    let file = app
        .add_file(Some("tt1"), MediaKind::Movie, "movie.mkv")
        .await;
    let path = "/titles/movie/tt1/streams?videoId=tt1";
    let list = app.get(ANNA, path).await.ok();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    assert_eq!(items[0]["id"], format!("library:{}", file.id));
    assert_eq!(items[0]["origin"], "library");
    assert_eq!(items[1]["id"], "r1");
    assert_eq!(list["errors"], json!(["One addon failed"]));

    let guest = app.get(As::User("guest", WATCH), path).await.ok();
    assert_eq!(guest["items"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn library_streams_remain_when_aiostreams_is_missing_or_down() {
    let app = TestApp::new().await;
    app.add_file(Some("tt1"), MediaKind::Movie, "movie.mkv")
        .await;
    let path = "/titles/movie/tt1/streams?videoId=tt1";
    *app.sources.fails.lock().unwrap() = true;
    let list = app.get(ANNA, path).await.ok();
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["errors"], json!(["AIOStreams does not answer"]));

    *app.sources.configured.lock().unwrap() = false;
    let list = app.get(ANNA, path).await.ok();
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["errors"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn streams_of_an_episode_offer_only_its_file() {
    let app = TestApp::new().await;
    app.add_file(Some("tt2"), MediaKind::Series, "s1e1.mkv")
        .await;
    let first = app
        .get(ANNA, "/titles/series/tt2/streams?videoId=tt2:1:1")
        .await
        .ok();
    assert_eq!(first["items"][0]["origin"], "library");
    let second = app
        .get(ANNA, "/titles/series/tt2/streams?videoId=tt2:1:2")
        .await
        .ok();
    assert_eq!(second["items"][0]["origin"], "remote");
}
