use std::path::PathBuf;

use acheron_core::media::MediaKind;
use acheron_core::playback::PlaybackInput;
use axum::http::{HeaderValue, Method, StatusCode, header};
use serde_json::{Value, json};

use crate::support::{ANNA, As, BEN, TestApp, WATCH, remote, request};

fn movie(extra: &Value) -> Value {
    let mut body = json!({
        "kind": "movie", "titleId": "tt1", "videoId": "tt1", "streamId": null,
        "bingeGroup": null, "startSecs": null, "audioIndex": null, "maxHeight": null,
        "capabilities": { "videoCodecs": ["h264"], "audioCodecs": ["aac"], "hdr": false },
    });
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    body
}

fn episode(video: &str) -> Value {
    movie(&json!({ "kind": "series", "titleId": "tt2", "videoId": video }))
}

async fn open(app: &TestApp, body: Value) -> Value {
    app.post(ANNA, "/playback", body).await.ok()
}

async fn report(app: &TestApp, session: &Value, position: f64) -> StatusCode {
    let path = format!("/playback/{}/progress", session["id"].as_str().unwrap());
    let body = json!({ "positionSecs": position, "durationSecs": 12, "paused": true });
    app.post(ANNA, &path, body).await.status
}

#[tokio::test]
async fn the_library_is_preferred() {
    let app = TestApp::new().await;
    app.add_file(Some("tt1"), MediaKind::Movie, "movie.mkv")
        .await;
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.status, StatusCode::CREATED);
    let id = reply.json["id"].as_str().unwrap().to_owned();
    assert_eq!(
        reply.header(header::LOCATION),
        format!("/api/v1/playback/{id}")
    );
    assert_eq!(reply.json["url"], format!("/api/v1/playback/{id}/file"));
    assert_eq!(reply.json["stream"]["origin"], "library");
    assert_eq!(reply.json["title"]["name"], "The Movie");
    assert_eq!(reply.json["nextEpisode"], Value::Null);
    assert!(!reply.text.contains("/srv/media"));
    assert_eq!(
        app.player.last().input,
        PlaybackInput::File(PathBuf::from("/srv/media/movie.mkv"))
    );
    assert_eq!(app.player.last().owner, "uid-anna");
}

#[tokio::test]
async fn library_sources_need_the_permission() {
    let app = TestApp::new().await;
    let file = app
        .add_file(Some("tt1"), MediaKind::Movie, "movie.mkv")
        .await;
    let guest = As::User("guest", WATCH);
    let picked = app.post(guest, "/playback", movie(&json!({}))).await.ok();
    assert_eq!(picked["stream"]["origin"], "remote");

    let id = format!("library:{}", file.id);
    let wanted = movie(&json!({ "streamId": id }));
    let reply = app.post(guest, "/playback", wanted.clone()).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(open(&app, wanted).await["stream"]["id"], id);
}

#[tokio::test]
async fn remote_sources_are_picked_by_group_then_cache() {
    let app = TestApp::new().await;
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "r2");
    assert!(
        session["url"]
            .as_str()
            .unwrap()
            .ends_with("/hls/index.m3u8")
    );
    let session = open(&app, movie(&json!({ "bingeGroup": "g3" }))).await;
    assert_eq!(session["stream"]["id"], "r3");
}

#[tokio::test]
async fn the_next_episode_uses_the_kind_of_source_of_the_last_one() {
    let app = TestApp::new().await;
    let mut first = episode("tt2:1:1");
    first["streamId"] = json!("r3");
    let session = open(&app, first).await;
    assert_eq!(session["title"]["episodeName"], "Part 1");
    assert_eq!(session["nextEpisode"]["videoId"], "tt2:1:2");
    report(&app, &session, 950.0).await;
    let session = open(&app, episode("tt2:1:2")).await;
    assert_eq!(session["stream"]["id"], "r3");
}

#[tokio::test]
async fn a_failing_pick_is_replaced_a_few_times() {
    let app = TestApp::new().await;
    app.player
        .unplayable
        .lock()
        .unwrap()
        .extend(["r2".into(), "r4".into()]);
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "r1");
    assert_eq!(app.player.opened(), ["r2", "r4", "r1"]);

    // The list goes on, but nobody waits for all of it.
    app.player.requests.lock().unwrap().clear();
    let names: Vec<String> = (0..9).map(|i| format!("x{i}")).collect();
    *app.sources.streams.lock().unwrap() =
        names.iter().map(|name| remote(name, None, true)).collect();
    app.player.unplayable.lock().unwrap().extend(names.clone());
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
    assert_eq!(reply.code(), "source_unplayable");
    assert_eq!(app.player.opened(), names[..6]);
}

#[tokio::test]
async fn a_source_without_the_language_it_claims_has_to_wait() {
    let app = TestApp::new().await;
    let preferences = json!({ "audioLanguages": ["de", "en"] });
    app.put(ANNA, "/preferences", preferences).await.ok();
    let labelled = |name: &str, language: &str| {
        let mut source = remote(name, None, true);
        source.info.languages = vec![language.into()];
        source
    };
    *app.sources.streams.lock().unwrap() = vec![
        labelled("english", "English"),
        labelled("false", "German"),
        labelled("dead", "German"),
        labelled("german", "German"),
    ];
    app.player.foreign.lock().unwrap().insert("false".into());
    app.player.unplayable.lock().unwrap().insert("dead".into());
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "german");
    assert_eq!(app.player.opened(), ["false", "dead", "german"]);

    // Nothing in German at all: what opened before, in another language.
    app.player.requests.lock().unwrap().clear();
    app.player
        .unplayable
        .lock()
        .unwrap()
        .insert("german".into());
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "false");
    assert_eq!(app.player.last().required_language, None);

    // Somebody who chooses a source gets it.
    let session = open(&app, movie(&json!({ "streamId": "false" }))).await;
    assert_eq!(session["stream"]["id"], "false");
}

#[tokio::test(start_paused = true)]
async fn silent_sources_leave_time_for_others_and_for_an_answer() {
    let app = TestApp::new().await;
    *app.metadata.silent.lock().unwrap() = true;
    app.player.silent.lock().unwrap().insert("r2".into());
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "r4");

    // The answer comes from the handler, not from the timeout of the server (504).
    app.player
        .silent
        .lock()
        .unwrap()
        .extend(["r4".into(), "r1".into(), "r3".into()]);
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
    assert_eq!(reply.code(), "source_unplayable");
}

#[tokio::test]
async fn a_broken_library_file_falls_back_to_remote_sources() {
    let app = TestApp::new().await;
    app.add_file(Some("tt1"), MediaKind::Movie, "movie.mkv")
        .await;
    app.player
        .unplayable
        .lock()
        .unwrap()
        .insert("movie.mkv".into());
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "r2");
}

#[tokio::test]
async fn a_chosen_source_is_not_replaced() {
    let app = TestApp::new().await;
    app.player.unplayable.lock().unwrap().insert("r1".into());
    let chosen = movie(&json!({ "streamId": "r1" }));
    let reply = app.post(ANNA, "/playback", chosen).await;
    assert_eq!(reply.code(), "source_unplayable");
    assert_eq!(app.player.opened(), ["r1"]);

    for gone in ["left-the-cache", "library:nonsense"] {
        let body = movie(&json!({ "streamId": gone }));
        let reply = app.post(ANNA, "/playback", body).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.code(), "stream_expired");
    }
}

#[tokio::test]
async fn a_full_server_and_missing_sources_have_their_own_codes() {
    let app = TestApp::new().await;
    app.player
        .busy
        .lock()
        .unwrap()
        .extend(["r1".into(), "r2".into(), "r3".into(), "r4".into()]);
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(reply.code(), "too_many_sessions");
    // Another source may need no conversion.
    app.player.busy.lock().unwrap().remove("r1");
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["stream"]["id"], "r1");
    app.player.busy.lock().unwrap().clear();

    app.sources.streams.lock().unwrap().clear();
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.code(), "no_streams");
    *app.sources.fails.lock().unwrap() = true;
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.code(), "upstream_error");
    *app.sources.configured.lock().unwrap() = false;
    let reply = app.post(ANNA, "/playback", movie(&json!({}))).await;
    assert_eq!(reply.code(), "no_streams");
}

#[tokio::test]
async fn playback_works_without_title_data() {
    let app = TestApp::new().await;
    *app.metadata.down.lock().unwrap() = true;
    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(session["title"]["name"], "r2.mkv");
}

#[tokio::test]
async fn an_unmatched_file_plays_like_any_title() {
    let app = TestApp::new().await;
    let file = app.add_file(None, MediaKind::Movie, "holiday.mkv").await;
    let id = format!("local:{}", file.id);
    let body = movie(&json!({ "titleId": id, "videoId": id }));
    let session = open(&app, body.clone()).await;
    assert_eq!(session["title"]["name"], "Holiday Video");

    let guest = app.post(As::User("guest", WATCH), "/playback", body).await;
    assert_eq!(guest.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn playback_resumes_a_little_earlier() {
    let app = TestApp::new().await;
    let session = open(&app, movie(&json!({}))).await;
    assert!(app.player.last().start_secs.abs() < f64::EPSILON);
    report(&app, &session, 400.0).await;
    let resumed = open(&app, movie(&json!({}))).await;
    assert!((app.player.last().start_secs - 395.0).abs() < f64::EPSILON);
    assert_eq!(resumed["startSecs"], 395.0);
    let session = open(&app, movie(&json!({ "startSecs": 10 }))).await;
    assert!((app.player.last().start_secs - 10.0).abs() < f64::EPSILON);
    report(&app, &session, 960.0).await;
    open(&app, movie(&json!({}))).await;
    assert!(app.player.last().start_secs.abs() < f64::EPSILON);
}

#[tokio::test]
async fn preferences_reach_the_player() {
    let app = TestApp::new().await;
    let preferences = json!({ "audioLanguages": ["ja", "de"], "maxHeight": 720 });
    app.put(ANNA, "/preferences", preferences).await.ok();
    open(&app, movie(&json!({}))).await;
    assert_eq!(app.player.last().preferred_languages, ["ja", "de"]);
    assert_eq!(app.player.last().max_height, Some(720));
    open(&app, movie(&json!({ "maxHeight": 480 }))).await;
    assert_eq!(app.player.last().max_height, Some(480));
}

#[tokio::test]
async fn without_a_choice_the_browser_names_the_language() {
    let app = TestApp::new().await;
    let own = app.get(ANNA, "/preferences").await.ok();
    assert_eq!(own["audioLanguages"], json!(["auto"]));
    assert_eq!(own["subtitles"], "off");
    assert_eq!(own["accountLanguage"], "en");
    let mut asked = request(ANNA, Method::GET, "/preferences", None);
    let header = HeaderValue::from_static("de-DE,de;q=0.9,en;q=0.8");
    asked.headers_mut().insert(header::ACCEPT_LANGUAGE, header);
    assert_eq!(app.send(asked).await.ok()["accountLanguage"], "de");
    let preferences = json!({ "audioLanguages": ["auto", "ja", "en"] });
    app.put(ANNA, "/preferences", preferences).await.ok();
    open(&app, movie(&json!({}))).await;
    assert_eq!(app.player.last().preferred_languages, ["en", "ja"]);
}

#[tokio::test]
async fn invalid_requests_are_refused() {
    let app = TestApp::new().await;
    for bad in [
        json!({ "startSecs": -1 }),
        json!({ "maxHeight": 1 }),
        json!({ "videoId": "" }),
        json!({ "capabilities": { "videoCodecs": vec!["h264"; 33] } }),
    ] {
        let reply = app.post(ANNA, "/playback", movie(&bad)).await;
        assert_eq!(reply.code(), "validation_failed", "{bad}");
    }
    assert_eq!(app.player.opened(), Vec::<String>::new());

    let session = open(&app, movie(&json!({}))).await;
    assert_eq!(
        report(&app, &session, -5.0).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let path = format!("/playback/{}/progress", session["id"].as_str().unwrap());
    let reply = app.post(ANNA, &path, json!({ "positionSecs": null })).await;
    assert_eq!(reply.code(), "invalid_body");
}

#[tokio::test]
async fn progress_is_saved_with_the_length_of_the_file() {
    let app = TestApp::new().await;
    let session = open(&app, episode("tt2:1:2")).await;
    // The browser reports 12 seconds loaded, the file has 1000.
    assert_eq!(report(&app, &session, 500.0).await, StatusCode::NO_CONTENT);
    let history = app.get(ANNA, "/history").await.ok();
    let entry = &history["items"][0];
    assert_eq!(entry["positionSecs"], 500.0);
    assert_eq!(entry["durationSecs"], 1000.0);
    assert_eq!(entry["watched"], false);
    assert_eq!(entry["name"], "The Series");
    assert_eq!(
        (&entry["season"], &entry["episode"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(entry["bingeGroup"], "g2");

    report(&app, &session, 5000.0).await;
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["positionSecs"], 1000.0);
    assert_eq!(history["items"][0]["watched"], true);

    // A look into the watched episode changes nothing.
    report(&app, &session, 3.0).await;
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["watched"], true);
}

#[tokio::test]
async fn sessions_belong_to_their_owner() {
    let app = TestApp::new().await;
    let session = open(&app, movie(&json!({}))).await;
    let path = format!("/playback/{}", session["id"].as_str().unwrap());
    assert_eq!(app.get(ANNA, &path).await.ok(), session);

    for part in ["", "/file", "/hls/index.m3u8", "/subtitles/0"] {
        let reply = app.get(BEN, &format!("{path}{part}")).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{part}");
    }
    let progress = json!({ "positionSecs": 100, "durationSecs": 1000 });
    let reply = app.post(BEN, &format!("{path}/progress"), progress).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    let reply = app.delete(BEN, &path).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);

    assert_eq!(app.delete(ANNA, &path).await.status, StatusCode::NO_CONTENT);
    assert_eq!(app.get(ANNA, &path).await.status, StatusCode::NOT_FOUND);

    // The last position may arrive after the request that ended the session.
    report(&app, &session, 300.0).await;
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["positionSecs"], 300.0);
}

#[tokio::test]
async fn the_last_report_counts_even_after_the_session_ended() {
    let app = TestApp::new().await;
    let session = open(&app, movie(&json!({}))).await;
    app.player.expire_all();
    assert_eq!(report(&app, &session, 300.0).await, StatusCode::NOT_FOUND);
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["positionSecs"], 300.0);

    // Opening another session clears what is left of ended ones.
    open(&app, movie(&json!({}))).await;
    assert_eq!(report(&app, &session, 600.0).await, StatusCode::NOT_FOUND);
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["positionSecs"], 300.0);
}

#[tokio::test]
async fn media_is_served_with_ranges_and_private_caching() {
    let app = TestApp::new().await;
    let session = open(&app, movie(&json!({}))).await;
    let path = format!("/playback/{}", session["id"].as_str().unwrap());

    let whole = app.get(ANNA, &format!("{path}/file")).await;
    assert_eq!(whole.status, StatusCode::OK);
    assert_eq!(whole.header(header::ACCEPT_RANGES), "bytes");
    assert_eq!(whole.header(header::CONTENT_LENGTH), "10");
    assert_eq!(whole.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
    assert!(!whole.headers.contains_key(header::CONTENT_ENCODING));

    let mut ranged = request(ANNA, Method::GET, &format!("{path}/file"), None);
    ranged
        .headers_mut()
        .insert(header::RANGE, "bytes=0-3".parse().unwrap());
    let part = app.send(ranged).await;
    assert_eq!(part.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(part.header(header::CONTENT_RANGE), "bytes 0-3/10");
    assert_eq!(part.text, "0123");

    let playlist = app.get(ANNA, &format!("{path}/hls/index.m3u8")).await;
    assert_eq!(playlist.header(header::CACHE_CONTROL), "private, no-store");
    assert_eq!(playlist.text, "#EXTM3U");
    let segment = app.get(ANNA, &format!("{path}/hls/00001.m4s")).await;
    assert_eq!(
        segment.header(header::CACHE_CONTROL),
        "private, max-age=300"
    );
    let outside = app.get(ANNA, &format!("{path}/hls/..%2Fsecret")).await;
    assert_eq!(outside.status, StatusCode::NOT_FOUND);

    let subtitle = app.get(ANNA, &format!("{path}/subtitles/2")).await;
    assert_eq!(
        subtitle.header(header::CONTENT_TYPE),
        "text/vtt; charset=utf-8"
    );
    assert!(subtitle.text.starts_with("WEBVTT"));
}

#[tokio::test]
async fn a_foreign_page_is_not_served_as_a_page() {
    let app = TestApp::new().await;
    let session = open(&app, movie(&json!({}))).await;
    *app.player.content_type.lock().unwrap() = Some("text/html".into());
    let path = format!("/playback/{}/file", session["id"].as_str().unwrap());
    let reply = app.get(ANNA, &path).await;
    assert_eq!(
        reply.header(header::CONTENT_TYPE),
        "application/octet-stream"
    );
}
