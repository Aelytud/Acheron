use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::support::{ALL, ANNA, As, TestApp, WATCH};

fn endpoints() -> Vec<(Method, String, Option<Value>, Option<&'static str>)> {
    let id = Uuid::nil();
    let get = |path: &str| (Method::GET, path.to_owned(), None, None);
    vec![
        get("/instance"),
        (Method::GET, "/status".into(), None, Some("system.read")),
        get("/home"),
        get("/home/rows/picks"),
        (Method::DELETE, "/home/continue/tt1".into(), None, None),
        get("/catalogs"),
        get("/catalogs/movies"),
        get("/search?q=the"),
        get("/titles/movie/tt1"),
        get("/titles/movie/tt1/streams?videoId=tt1"),
        get("/titles/movie/tt1/related"),
        (
            Method::PUT,
            "/titles/movie/tt1/watched".into(),
            Some(json!({ "videoIds": ["tt1"], "watched": true })),
            None,
        ),
        (
            Method::PUT,
            "/titles/movie/tt1/import".into(),
            Some(json!({ "watchlist": true })),
            None,
        ),
        (
            Method::PUT,
            "/titles/movie/tt1/opinion".into(),
            Some(json!({ "liked": true })),
            None,
        ),
        (
            Method::GET,
            "/titles/movie/tt1/images/poster".into(),
            None,
            Some("library.read"),
        ),
        (
            Method::GET,
            format!("/library/files/{id}/frame?at=1&slot=poster"),
            None,
            Some("library.manage"),
        ),
        (
            Method::GET,
            "/library/titles/movie/tt1".into(),
            None,
            Some("library.manage"),
        ),
        (
            Method::PUT,
            "/library/titles/movie/tt1".into(),
            Some(json!({})),
            Some("library.manage"),
        ),
        (
            Method::PUT,
            "/library/titles/movie/tt1/images/poster".into(),
            None,
            Some("library.manage"),
        ),
        (
            Method::POST,
            "/library/titles/movie/tt1/images/poster/frame".into(),
            Some(json!({ "fileId": id, "atSecs": 1 })),
            Some("library.manage"),
        ),
        (
            Method::DELETE,
            "/library/titles/movie/tt1/images/poster".into(),
            None,
            Some("library.manage"),
        ),
        (
            Method::POST,
            "/playback".into(),
            Some(json!({ "kind": "movie", "titleId": "tt1", "videoId": "tt1" })),
            None,
        ),
        get(&format!("/playback/{id}")),
        (Method::DELETE, format!("/playback/{id}"), None, None),
        (
            Method::POST,
            format!("/playback/{id}/progress"),
            Some(json!({ "positionSecs": 1, "durationSecs": 2, "paused": false })),
            None,
        ),
        get(&format!("/playback/{id}/file")),
        get(&format!("/playback/{id}/hls/index.m3u8")),
        get(&format!("/playback/{id}/subtitles/0")),
        get("/watchlist"),
        (Method::PUT, "/watchlist/movie/tt1".into(), None, None),
        (Method::DELETE, "/watchlist/movie/tt1".into(), None, None),
        get("/history"),
        (Method::DELETE, "/history/tt1".into(), None, None),
        get("/preferences"),
        (Method::PUT, "/preferences".into(), Some(json!({})), None),
        (
            Method::GET,
            format!("/library/files/{id}/scenes/0"),
            None,
            Some("library.read"),
        ),
        (
            Method::GET,
            "/library/files".into(),
            None,
            Some("library.read"),
        ),
        (
            Method::PUT,
            format!("/library/files/{id}/match"),
            Some(json!({ "kind": "movie", "titleId": "tt1" })),
            Some("library.manage"),
        ),
        (
            Method::GET,
            "/library/scan".into(),
            None,
            Some("library.read"),
        ),
        (
            Method::POST,
            "/library/scan".into(),
            None,
            Some("library.manage"),
        ),
        get("/tokens"),
        (
            Method::POST,
            "/tokens".into(),
            Some(json!({ "name": "script" })),
            None,
        ),
        (Method::DELETE, format!("/tokens/{id}"), None, None),
    ]
}

#[tokio::test]
async fn this_list_and_the_documented_permissions_are_complete() {
    let app = TestApp::new().await;
    let mut tested = std::collections::BTreeSet::new();
    for (method, path, _, extra) in endpoints() {
        let (name, operation) = app.document.operation(&method, &path).unwrap();
        let mut permissions = WATCH.to_vec();
        permissions.extend(extra);
        assert_eq!(operation["x-required-permissions"], json!(permissions));
        tested.insert(name);
    }
    assert_eq!(tested, app.document.operations());
}

#[tokio::test]
async fn every_endpoint_needs_a_person() {
    let app = TestApp::new().await;
    for (method, path, body, _) in endpoints() {
        let reply = app.call(As::Anonymous, method.clone(), &path, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(reply.code(), "unauthenticated");
    }
}

#[tokio::test]
async fn every_endpoint_needs_its_permissions() {
    let app = TestApp::new().await;
    for (method, path, body, extra) in endpoints() {
        for missing in std::iter::once("media.watch").chain(extra) {
            let rest: Vec<_> = ALL.iter().copied().filter(|p| *p != missing).collect();
            let who = As::User("guest", &rest);
            let reply = app.call(who, method.clone(), &path, body.clone()).await;
            assert_eq!(
                reply.status,
                StatusCode::FORBIDDEN,
                "{method} {path} without {missing}"
            );
            assert_eq!(reply.code(), "forbidden");
        }
        let mut enough = WATCH.to_vec();
        enough.extend(extra);
        let reply = app
            .call(As::User("member", &enough), method.clone(), &path, body)
            .await;
        assert!(
            reply.status.is_success() || reply.status == StatusCode::NOT_FOUND,
            "{method} {path}: {} {}",
            reply.status,
            reply.text
        );
    }
}

#[tokio::test]
async fn the_access_groups_are_served() {
    let app = TestApp::new().await;
    let permissions = app.get(ANNA, "/rbac/permissions").await.ok();
    assert_eq!(permissions["permissions"][0]["key"], "media.watch");
    assert_eq!(
        app.get(ANNA, "/rbac/groups").await.status,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test(start_paused = true)]
async fn instance_and_status_describe_the_server() {
    let app = TestApp::new().await;
    let instance = app.get(ANNA, "/instance").await.ok();
    assert_eq!(instance["name"], "Acheron");
    assert_eq!(instance["sourcesConfigured"], true);

    let admin = As::User("root", ALL);
    let status = app.get(admin, "/status").await.ok();
    assert_eq!(
        status["aiostreams"],
        json!({ "configured": true, "ok": true, "version": "2.38.1", "error": null })
    );
    assert_eq!(status["playback"]["maxSessions"], 12);

    // AIOStreams is not asked again for half a minute.
    *app.sources.fails.lock().unwrap() = true;
    let status = app.get(admin, "/status").await.ok();
    assert_eq!(status["aiostreams"]["ok"], true);
    assert_eq!(*app.sources.checks.lock().unwrap(), 1);
    tokio::time::advance(std::time::Duration::from_secs(31)).await;
    let status = app.get(admin, "/status").await.ok();
    assert_eq!(status["aiostreams"]["ok"], false);
    assert_eq!(status["aiostreams"]["error"], "AIOStreams does not answer");

    *app.sources.configured.lock().unwrap() = false;
    let status = app.get(admin, "/status").await.ok();
    assert_eq!(status["aiostreams"]["configured"], false);
}
