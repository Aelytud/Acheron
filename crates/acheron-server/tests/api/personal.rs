use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::{ANNA, As, BEN, TestApp};
use acheron_core::media::MediaKind;

#[tokio::test]
async fn the_watchlist_is_personal() {
    let app = TestApp::new().await;
    let entry = app
        .put(ANNA, "/watchlist/movie/tt1", Value::Null)
        .await
        .ok();
    assert_eq!(entry["title"]["name"], "The Movie");
    let list = app.get(ANNA, "/watchlist").await.ok();
    assert_eq!(list["items"][0], entry);
    assert_eq!(app.get(BEN, "/watchlist").await.ok()["items"], json!([]));

    app.delete(BEN, "/watchlist/movie/tt1").await.ok();
    let list = app.get(ANNA, "/watchlist").await.ok();
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let reply = app.delete(ANNA, "/watchlist/movie/tt1").await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(app.get(ANNA, "/watchlist").await.ok()["items"], json!([]));

    let unknown = app.put(ANNA, "/watchlist/movie/tt9", Value::Null).await;
    assert_eq!(unknown.code(), "not_found");
}

#[tokio::test]
async fn preferences_are_checked_and_personal() {
    let app = TestApp::new().await;
    let defaults = app.get(ANNA, "/preferences").await.ok();
    assert_eq!(defaults["autoplayNext"], true);
    let mut wanted = defaults.clone();
    let own = |mut p: Value| {
        p.as_object_mut().unwrap().remove("accountLanguage");
        p
    };
    wanted["autoplayNext"] = json!(false);
    wanted["maxHeight"] = json!(1080);
    let saved = app
        .put(ANNA, "/preferences", own(wanted.clone()))
        .await
        .ok();
    assert_eq!(saved, wanted);
    assert_eq!(app.get(ANNA, "/preferences").await.ok(), wanted);
    assert_eq!(app.get(BEN, "/preferences").await.ok(), defaults);

    for bad in [
        json!({ "audioLanguages": ["German"] }),
        json!({ "subtitleLanguages": vec!["de"; 11] }),
        json!({ "maxHeight": 0 }),
    ] {
        let reply = app.put(ANNA, "/preferences", bad).await;
        assert_eq!(reply.code(), "validation_failed");
    }
    let reply = app.put(ANNA, "/preferences", json!({ "x": 1 })).await;
    assert_eq!(reply.code(), "invalid_body");
}

#[tokio::test]
async fn a_season_is_marked_and_the_history_is_paged_in_order() {
    let app = TestApp::new().await;
    let path = "/titles/series/tt2/watched";
    let all = json!({ "videoIds": ["tt2:2:1", "tt2:1:1", "tt2:1:2", "tt2:1:1"], "watched": true });
    assert_eq!(
        app.put(ANNA, path, all).await.status,
        StatusCode::NO_CONTENT
    );

    let first = app.get(ANNA, "/history?limit=2").await.ok();
    let ids = |page: &Value| -> Vec<String> {
        let items = page["items"].as_array().unwrap();
        items
            .iter()
            .map(|p| p["videoId"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(ids(&first), ["tt2:2:1", "tt2:1:2"]);
    let cursor = first["nextCursor"].as_str().unwrap();
    let second = app
        .get(ANNA, &format!("/history?limit=2&cursor={cursor}"))
        .await
        .ok();
    assert_eq!(ids(&second), ["tt2:1:1"]);
    assert_eq!(second["nextCursor"], Value::Null);
    assert_eq!(app.get(BEN, "/history").await.ok()["items"], json!([]));

    let undo = json!({ "videoIds": ["tt2:1:2"], "watched": false });
    app.put(ANNA, path, undo).await.ok();
    let title = app.get(ANNA, "/titles/series/tt2").await.ok();
    assert_eq!(title["progress"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn marking_checks_the_videos() {
    let app = TestApp::new().await;
    let path = "/titles/series/tt2/watched";
    for ids in [json!([]), json!(["tt1"]), json!(vec!["tt2:1:1"; 2001])] {
        let body = json!({ "videoIds": ids, "watched": true });
        assert_eq!(app.put(ANNA, path, body).await.code(), "validation_failed");
    }
}

#[tokio::test]
async fn history_entries_can_be_removed() {
    let app = TestApp::new().await;
    let body = json!({ "videoIds": ["tt2:1:1", "tt2:1:2"], "watched": true });
    app.put(ANNA, "/titles/series/tt2/watched", body).await.ok();
    app.delete(BEN, "/history/tt2").await.ok();
    app.delete(ANNA, "/history/tt2?videoId=tt2:1:1").await.ok();
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"].as_array().unwrap().len(), 1);
    let reply = app.delete(ANNA, "/history/tt2").await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(app.get(ANNA, "/history").await.ok()["items"], json!([]));
}

#[tokio::test]
async fn history_checks_limit_and_cursor() {
    let app = TestApp::new().await;
    for limit in ["0", "201"] {
        let reply = app.get(ANNA, &format!("/history?limit={limit}")).await;
        assert_eq!(reply.code(), "validation_failed");
    }
    let reply = app.get(ANNA, "/history?cursor=yesterday").await;
    assert_eq!(reply.code(), "bad_request");
}

#[tokio::test]
async fn saved_lists_hide_library_videos_from_people_without_the_library() {
    let app = TestApp::new().await;
    let file = app.add_file(None, MediaKind::Movie, "holiday.mkv").await;
    let id = format!("local:{}", file.id);
    let watched = json!({ "videoIds": [id], "watched": true });
    app.put(ANNA, &format!("/titles/movie/{id}/watched"), watched)
        .await
        .ok();
    app.put(ANNA, &format!("/watchlist/movie/{id}"), json!(null))
        .await
        .ok();
    let without = As::User("anna", &["media.watch"]);
    for path in ["/history", "/watchlist"] {
        let seen = app.get(ANNA, path).await.ok();
        assert_eq!(seen["items"].as_array().unwrap().len(), 1, "{path}");
        assert_eq!(app.get(without, path).await.ok()["items"], json!([]));
    }
    let home = app.get(without, "/home").await.ok().to_string();
    assert!(!home.contains(&id));
}

#[tokio::test]
async fn progress_of_another_app_is_taken_over() {
    let app = TestApp::new().await;
    let path = "/titles/series/tt2/import";
    let body = json!({ "watchlist": true, "videos": [
        { "videoId": "tt2:1:2", "positionSecs": 600, "durationSecs": 2400, "at": "2025-03-02T20:00:00Z" },
        { "videoId": "tt2:1:1", "watched": true, "at": "2025-03-01T20:00:00Z" },
        { "videoId": "tt2:9:9", "watched": true, "at": "2025-03-01T20:00:00Z" },
    ] });
    let reply = app.put(ANNA, path, body.clone()).await.ok();
    assert_eq!(reply, json!({ "saved": 2, "kept": 0, "unknown": 1 }));

    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["videoId"], "tt2:1:2");
    assert_eq!(history["items"][0]["positionSecs"], 600.0);
    assert_eq!(history["items"][0]["watched"], false);
    assert_eq!(history["items"][1]["videoId"], "tt2:1:1");
    assert_eq!(history["items"][1]["watched"], true);
    let list = app.get(ANNA, "/watchlist").await.ok();
    assert_eq!(list["items"][0]["title"]["id"], "tt2");
    assert_eq!(app.get(BEN, "/history").await.ok()["items"], json!([]));

    // What was watched here in the meantime stays.
    let watched = json!({ "videoIds": ["tt2:1:2"], "watched": true });
    app.put(ANNA, "/titles/series/tt2/watched", watched)
        .await
        .ok();
    let again = app.put(ANNA, path, body).await.ok();
    assert_eq!(again["kept"], 1);
    let history = app.get(ANNA, "/history").await.ok();
    assert_eq!(history["items"][0]["videoId"], "tt2:1:2");
    assert_eq!(history["items"][0]["watched"], true);
}

#[tokio::test]
async fn an_import_is_checked() {
    let app = TestApp::new().await;
    let film = "/titles/movie/tt1/import";
    let far = json!({ "videos": [{ "videoId": "tt1", "positionSecs": 95, "durationSecs": 100, "at": "2999-01-01T00:00:00Z" }] });
    assert_eq!(app.put(ANNA, film, far).await.ok()["saved"], 1);
    let entry = app.get(ANNA, "/history").await.ok()["items"][0].clone();
    assert_eq!(entry["watched"], true);
    assert!(entry["updatedAt"].as_str().unwrap() < "2999");

    let below = json!({ "videos": [{ "videoId": "tt1", "positionSecs": -1, "at": "2025-01-01T00:00:00Z" }] });
    assert_eq!(app.put(ANNA, film, below).await.code(), "validation_failed");
    let unknown = app.put(ANNA, "/titles/movie/tt9/import", json!({})).await;
    assert_eq!(unknown.code(), "not_found");
}
