use acheron_core::media::MediaKind;
use axum::http::{Method, StatusCode};
use serde_json::json;

use crate::support::{ALL, ANNA, As, TestApp};

const ADMIN: As<'static> = As::User("root", ALL);

#[tokio::test]
async fn files_are_listed_by_state() {
    let app = TestApp::new().await;
    app.add_file(Some("tt1"), MediaKind::Movie, "b.mkv").await;
    app.add_file(None, MediaKind::Movie, "a.mkv").await;
    let paths = async |query: &str| -> Vec<String> {
        let list = app.get(ANNA, &format!("/library/files{query}")).await.ok();
        let items = list["items"].as_array().unwrap();
        items
            .iter()
            .map(|f| f["path"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(paths("").await, ["a.mkv", "b.mkv"]);
    assert_eq!(paths("?state=matched").await, ["b.mkv"]);
    assert_eq!(paths("?state=unmatched").await, ["a.mkv"]);
    let reply = app.get(ANNA, "/library/files?state=odd").await;
    assert_eq!(reply.code(), "invalid_query");
}

#[tokio::test]
async fn a_match_is_checked_and_saved() {
    let app = TestApp::new().await;
    let file = app.add_file(None, MediaKind::Movie, "a.mkv").await;
    let path = format!("/library/files/{}/match", file.id);
    for bad in [
        json!({ "kind": "series", "titleId": "tt2" }),
        json!({ "kind": "movie", "titleId": format!("local:{}", file.id) }),
        json!({ "kind": "movie", "titleId": "" }),
    ] {
        assert_eq!(app.put(ADMIN, &path, bad).await.code(), "validation_failed");
    }
    let good = json!({ "kind": "movie", "titleId": "tt1" });
    let saved = app.put(ADMIN, &path, good).await.ok();
    assert_eq!(saved["titleId"], "tt1");
    assert_eq!(saved["matchLocked"], true);
    let cleared = json!({ "kind": "movie", "titleId": null });
    assert!(app.put(ADMIN, &path, cleared).await.ok()["titleId"].is_null());
}

#[tokio::test]
async fn one_scan_runs_at_a_time() {
    let app = TestApp::new().await;
    let start = || app.call(ADMIN, Method::POST, "/library/scan", None);
    assert_eq!(start().await.status, StatusCode::ACCEPTED);
    assert_eq!(app.get(ANNA, "/library/scan").await.ok()["running"], true);
    let again = start().await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.code(), "conflict");

    *app.library.configured.lock().unwrap() = false;
    assert_eq!(start().await.code(), "unavailable");
}
