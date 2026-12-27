use acheron_core::media::{MediaKind, TitleSummary};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::support::{ALL, ANNA, As, TestApp, WATCH, summary};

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
        get("/people"),
        get("/seen"),
        get("/tiers"),
        (
            Method::PUT,
            "/tiers".into(),
            Some(json!({ "titles": [] })),
            None,
        ),
        (Method::PUT, "/tiers/share".into(), None, None),
        (Method::DELETE, "/tiers/share".into(), None, None),
        get(&format!("/shared-tiers/{id}")),
        (
            Method::POST,
            "/people".into(),
            Some(json!({ "name": "Kim", "color": 1 })),
            None,
        ),
        (
            Method::PUT,
            format!("/people/{id}"),
            Some(json!({ "name": "Kim", "color": 1 })),
            None,
        ),
        (Method::DELETE, format!("/people/{id}"), None, None),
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
            Method::GET,
            "/library/folders".into(),
            None,
            Some("rbac.read"),
        ),
        (
            Method::PUT,
            "/library/folders".into(),
            Some(json!({ "folder": "Media/Club", "groups": ["club"] })),
            Some("rbac.manage"),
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

/// Only in a group that a folder is shared with.
const CLUB: As<'static> = As::User("cleo", &["club"]);

async fn share(app: &TestApp, folder: &str) {
    let body = json!({ "folder": folder, "groups": ["grp-acheron-club"] });
    let reply = app
        .put(As::User("root", ALL), "/library/folders", body)
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
}

fn ids(items: &Value) -> Vec<String> {
    let items = items.as_array().unwrap();
    items
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn a_shared_folder_is_all_its_group_sees() {
    let app = TestApp::new().await;
    let own = app
        .add_file(Some("tt1"), MediaKind::Movie, "Club/movie.mkv")
        .await;
    let trip = app.add_file(None, MediaKind::Movie, "Club/trip.mkv").await;
    let other = app
        .add_file(Some("tt2"), MediaKind::Series, "Club 2/series.mkv")
        .await;
    let foreign = app.add_file(None, MediaKind::Movie, "private.mkv").await;
    let reply = app.get(CLUB, "/home").await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "nothing is shared yet");
    share(&app, "Media/Club").await;

    let instance = app.get(CLUB, "/instance").await.ok();
    assert_eq!(
        (&instance["catalog"], &instance["library"]),
        (&json!(false), &json!(true))
    );
    let trip_id = format!("local:{}", trip.id);
    let mut files = ids(&app.get(CLUB, "/library/files").await.ok()["items"]);
    files.sort();
    let mut expected = [own.id.to_string(), trip.id.to_string()];
    expected.sort();
    assert_eq!(files, expected);

    // Neither the catalog nor other folders, wherever titles are listed.
    assert_eq!(app.get(CLUB, "/catalogs").await.ok()["items"], json!([]));
    assert_eq!(
        app.get(CLUB, "/search?q=the").await.ok()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for path in [
        "/catalogs/movies",
        "/home/rows/picks",
        "/library/scan",
        "/library/folders",
    ] {
        let reply = app.get(CLUB, path).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
    }
    for id in ["tt1", "tt2", &trip_id, &format!("local:{}", foreign.id)] {
        let title: TitleSummary = summary(id, MediaKind::Movie, id);
        app.store
            .add_to_watchlist("uid-cleo", &title)
            .await
            .unwrap();
    }
    let watchlist = app.get(CLUB, "/watchlist").await.ok();
    let mut listed: Vec<_> = watchlist["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["title"]["id"].as_str().unwrap())
        .collect();
    listed.sort_unstable();
    assert_eq!(listed, [trip_id.as_str(), "tt1"]);
    let home = app.get(CLUB, "/home").await.ok();
    for text in ["tt2", &foreign.id.to_string(), &other.id.to_string()] {
        assert!(!home.to_string().contains(text), "{text} in {home}");
    }
    assert!(home.to_string().contains(&trip_id));

    // Single titles.
    for (path, open) in [
        ("/titles/movie/tt1".to_owned(), true),
        (format!("/titles/movie/{trip_id}"), true),
        ("/titles/series/tt2".to_owned(), false),
        (format!("/titles/movie/local:{}", foreign.id), false),
        ("/titles/movie/tt9".to_owned(), false),
    ] {
        let reply = app.get(CLUB, &path).await;
        let expected = if open {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(reply.status, expected, "{path}");
        let related = app.get(CLUB, &format!("{path}/related")).await;
        assert!(!related.text.contains("tt2"), "{path}: {}", related.text);
    }
    let streams = app
        .get(CLUB, "/titles/movie/tt1/streams?videoId=tt1")
        .await
        .ok();
    let streams = streams["items"].as_array().unwrap();
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0]["origin"], "library");
    let reply = app
        .get(CLUB, "/titles/series/tt2/streams?videoId=tt2:1:1")
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);

    // Playing.
    let play = async |kind: &str, title: &str, stream: Option<&str>| {
        let body = json!({ "kind": kind, "titleId": title, "videoId": title, "streamId": stream });
        app.post(CLUB, "/playback", body).await.status
    };
    assert_eq!(play("movie", "tt1", None).await, StatusCode::CREATED);
    assert_eq!(play("movie", &trip_id, None).await, StatusCode::CREATED);
    assert_eq!(
        play("movie", "tt1", Some("r1")).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(play("series", "tt2", None).await, StatusCode::NOT_FOUND);
    let foreign_stream = format!("library:{}", foreign.id);
    let reply = play("movie", "tt1", Some(&foreign_stream)).await;
    assert_eq!(reply, StatusCode::NOT_FOUND);

    // Taken back.
    let body = json!({ "folder": "Media/Club", "groups": [] });
    app.put(As::User("root", ALL), "/library/folders", body)
        .await;
    assert_eq!(app.get(CLUB, "/home").await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_shared_folder_adds_to_the_catalog() {
    let app = TestApp::new().await;
    let trip = app.add_file(None, MediaKind::Movie, "Club/trip.mkv").await;
    app.add_file(None, MediaKind::Movie, "private.mkv").await;
    share(&app, "Media/Club").await;
    let member = As::User("mia", &["media.watch", "club"]);
    let files = app.get(member, "/library/files").await.ok();
    assert_eq!(ids(&files["items"]), [trip.id.to_string()]);
    assert_eq!(
        app.get(member, "/catalogs/movies").await.status,
        StatusCode::OK
    );

    // A limited token does only what it names.
    let token = |scopes: Value| json!({ "name": "t", "scopes": scopes });
    for (scopes, status) in [
        (json!(["media.watch"]), StatusCode::FORBIDDEN),
        (Value::Null, StatusCode::OK),
    ] {
        let made = app.post(member, "/tokens", token(scopes)).await.ok();
        let token = As::Token(made["token"].as_str().unwrap());
        assert_eq!(app.get(token, "/library/files").await.status, status);
    }
}

#[tokio::test]
async fn folders_are_offered_with_their_groups() {
    let app = TestApp::new().await;
    app.add_file(None, MediaKind::Movie, "Club/a.mkv").await;
    app.add_file(None, MediaKind::Movie, "Club/2025/b.mkv")
        .await;
    app.add_file(None, MediaKind::Movie, "c.mkv").await;
    share(&app, "Media/Club").await;
    share(&app, "Media/Gone").await;
    let admin = As::User("root", ALL);
    assert_eq!(
        app.get(admin, "/library/folders").await.ok()["items"],
        json!([
            { "folder": "Media", "files": 3, "groups": [] },
            { "folder": "Media/Club", "files": 2, "groups": ["grp-acheron-club"] },
            { "folder": "Media/Club/2025", "files": 1, "groups": [] },
            { "folder": "Media/Gone", "files": 0, "groups": ["grp-acheron-club"] },
        ])
    );
    for bad in [
        json!({ "folder": " ", "groups": [] }),
        json!({ "folder": "Media", "groups": [""] }),
    ] {
        let reply = app.put(admin, "/library/folders", bad).await;
        assert_eq!(reply.code(), "validation_failed");
    }
}
