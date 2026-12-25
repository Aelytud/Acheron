use acheron_core::media::{FileScenes, MediaKind, Scene, Traits};
use axum::body::Body;
use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};

use crate::support::{ALL, ANNA, As, TestApp, detail, request, summary};

const ADMIN: As<'static> = As::User("root", ALL);

#[tokio::test]
async fn a_library_title_gets_a_name_and_texts() {
    let app = TestApp::new().await;
    let file = app.add_file(None, MediaKind::Movie, "holiday.mkv").await;
    let id = file.effective_title_id();
    let edit =
        json!({ "name": " Italy 2024 ", "year": "2024", "genres": ["Family"], "rating": 9.0 });
    let path = format!("/library/titles/movie/{id}");
    assert_eq!(
        app.put(ADMIN, &path, edit.clone()).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.put(ANNA, &path, edit).await.status,
        StatusCode::FORBIDDEN
    );

    let page = app.get(ANNA, &format!("/titles/movie/{id}")).await.ok();
    assert_eq!(page["name"], "Italy 2024");
    assert_eq!(page["genres"], json!(["Family"]));
    assert_eq!(page["editable"], false);
    let found = app.get(ANNA, "/search?q=italy").await.ok();
    assert_eq!(found["items"][0]["id"], id);
    let files = app.get(ANNA, "/library/files").await.ok();
    assert_eq!(files["items"][0]["titleName"], "Italy 2024");
    let home = app.get(ANNA, "/home").await.ok();
    assert_eq!(home["rows"][0]["items"][0]["name"], "Italy 2024");

    let before = app.get(ADMIN, &path).await.ok();
    assert_eq!(before["original"]["name"], "Holiday Video");
    assert_eq!(before["edit"]["name"], "Italy 2024");
    let bad = app.put(ADMIN, &path, json!({ "rating": 12 })).await;
    assert_eq!(bad.json["errors"][0]["field"], "rating");
    app.put(ADMIN, &path, json!({})).await;
    let page = app.get(ADMIN, &format!("/titles/movie/{id}")).await.ok();
    assert_eq!(page["name"], "Holiday Video");
    assert_eq!(page["editable"], true);
}

#[tokio::test]
async fn titles_outside_the_library_cannot_be_changed() {
    let app = TestApp::new().await;
    let reply = app
        .put(ADMIN, "/library/titles/movie/tt1", json!({ "name": "X" }))
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn pictures_come_from_the_video_or_an_upload() {
    let app = TestApp::new().await;
    let file = app.add_file(None, MediaKind::Movie, "holiday.mkv").await;
    let id = file.effective_title_id();
    let path = format!("/library/titles/movie/{id}/images/poster");
    let body = json!({ "fileId": file.id, "atSecs": 30 });
    let reply = app.post(ADMIN, &format!("{path}/frame"), body).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.text);

    let page = app.get(ANNA, &format!("/titles/movie/{id}")).await.ok();
    let poster = page["poster"].as_str().unwrap().to_owned();
    assert!(poster.ends_with("&focus=60-20"), "{poster}");
    let picture = app.get(ANNA, poster.strip_prefix("/api/v1").unwrap()).await;
    assert_eq!(picture.header(header::CONTENT_TYPE), "image/jpeg");
    assert!(picture.text.contains("30 Poster"));

    let late = json!({ "fileId": file.id, "atSecs": 5000 });
    let reply = app.post(ADMIN, &format!("{path}/frame"), late).await;
    assert!(reply.status.is_client_error());

    let upload = |bytes: &'static [u8]| {
        let mut upload = request(ADMIN, Method::PUT, &path, None);
        *upload.body_mut() = Body::from(bytes);
        app.send(upload)
    };
    assert!(upload(b"<svg></svg>").await.status.is_client_error());
    assert_eq!(
        upload(b"\xFF\xD8\xFFnew").await.status,
        StatusCode::NO_CONTENT
    );
    let state = app
        .get(ADMIN, &format!("/library/titles/movie/{id}"))
        .await
        .ok();
    assert_eq!(state["poster"], "chosen");
    assert_eq!(state["background"], "original");
    assert_eq!(
        app.delete(ADMIN, &path).await.status,
        StatusCode::NO_CONTENT
    );
    let page = app.get(ANNA, &format!("/titles/movie/{id}")).await.ok();
    assert_eq!(page["poster"], Value::Null);
}

#[tokio::test]
async fn an_own_video_has_facts_scenes_and_neighbours() {
    let app = TestApp::new().await;
    let file = app.add_file(None, MediaKind::Movie, "holiday.mkv").await;
    let other = app.add_file(None, MediaKind::Movie, "beach.mkv").await;
    let scenes = FileScenes {
        file_id: file.id,
        modified_at: file.modified_at,
        scenes: vec![Scene {
            at_secs: 12.5,
            title: None,
        }],
    };
    let pictures = [b"scene".to_vec()];
    app.store.save_scenes(&scenes, &pictures).await.unwrap();

    let page = format!("/titles/movie/{}", file.effective_title_id());
    let title = app.get(ANNA, &page).await.ok();
    let video = &title["files"][0];
    assert_eq!(video["name"], "holiday.mkv");
    assert_eq!(video["videoId"], file.effective_title_id());
    assert_eq!(video["scenes"][0]["atSecs"], 12.5);
    let picture = video["scenes"][0]["picture"].as_str().unwrap();
    let path = picture.strip_prefix("/api/v1").unwrap();
    assert_eq!(app.get(ANNA, path).await.text, "scene");
    let watcher = As::User("w", crate::support::WATCH);
    assert_eq!(app.get(watcher, path).await.status, StatusCode::FORBIDDEN);

    let related = app.get(ANNA, &format!("{page}/related")).await.ok();
    assert_eq!(related["rows"][0]["id"], "library");
    let ids = &related["rows"][0]["items"];
    assert_eq!(ids[0]["id"], other.effective_title_id());
    assert_eq!(ids.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn home_recommends_from_what_was_watched_and_said() {
    let app = TestApp::new().await;
    for i in 0..24 {
        let (genre, text, country) = if i % 2 == 0 {
            ("Sci-Fi", "An astronaut lost in space.", "United States")
        } else {
            ("Animation", "A student with magic.", "Japan")
        };
        let mut title = summary(
            &format!("x{i}"),
            MediaKind::Movie,
            &format!("Film {i} here"),
        );
        title.genres = vec![genre.into()];
        title.poster = Some("https://img.test/p.jpg".into());
        title.description = Some(text.into());
        title.traits = Traits {
            countries: vec![country.into()],
            ..Traits::default()
        };
        let title = detail(title, Vec::new());
        app.metadata
            .titles
            .lock()
            .unwrap()
            .insert(title.summary.id.clone(), title);
    }
    assert!(app.pool.refresh(app.metadata.as_ref()).await >= 24);

    let video = json!({ "videoIds": ["x0"], "watched": true });
    app.put(ANNA, "/titles/movie/x0/watched", video).await;
    let home = app.get(ANNA, "/home").await.ok();
    let rows = home["rows"].as_array().unwrap();
    let because = rows.iter().find(|r| r["id"] == "because:x0").unwrap();
    assert_eq!(because["title"], "Because you watched Film 0 here");
    let items = because["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .all(|t| t["genres"][0] == "Sci-Fi" && t["id"] != "x0")
    );
    let anime = app.get(ANNA, "/home/rows/theme:anime").await.ok();
    assert_eq!(anime["items"].as_array().unwrap().len(), 12);
    let unknown = app.get(ANNA, "/home/rows/theme:nothing").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    let refused = json!({ "liked": false });
    app.put(ANNA, "/titles/movie/x1/opinion", refused).await;
    assert_eq!(
        app.get(ANNA, "/titles/movie/x1").await.ok()["opinion"],
        false
    );
    let anime = app.get(ANNA, "/home/rows/theme:anime").await.ok();
    assert_eq!(anime["items"].as_array().unwrap().len(), 11);
    app.put(ANNA, "/titles/movie/x1/opinion", json!({ "liked": null }))
        .await;
    assert_eq!(
        app.get(ANNA, "/titles/movie/x1").await.ok()["opinion"],
        Value::Null
    );
}
