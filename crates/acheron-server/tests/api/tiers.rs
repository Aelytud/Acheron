use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::{ANNA, BEN, TestApp};

async fn watch(app: &TestApp) {
    for (path, ids) in [
        ("/titles/movie/tt1/watched", json!(["tt1"])),
        ("/titles/series/tt2/watched", json!(["tt2:1:1", "tt2:1:2"])),
    ] {
        let body = json!({ "videoIds": ids, "watched": true });
        app.put(ANNA, path, body).await.ok();
    }
}

#[tokio::test]
async fn everything_played_is_listed_once() {
    let app = TestApp::new().await;
    watch(&app).await;
    // Taken out of Continue watching, but still seen.
    app.delete(ANNA, "/home/continue/tt2").await.ok();
    let seen = app.get(ANNA, "/seen").await.ok();
    let mut seen: Vec<_> = seen["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["latest"]["titleId"].clone(), s["watched"].clone()))
        .collect();
    seen.sort_by_key(|(id, _)| id.to_string());
    assert_eq!(seen, [(json!("tt1"), json!(1)), (json!("tt2"), json!(2))]);
    assert_eq!(app.get(BEN, "/seen").await.ok()["items"], json!([]));
}

#[tokio::test]
async fn a_list_is_private_until_it_is_shared() {
    let app = TestApp::new().await;
    watch(&app).await;
    let list = json!({ "titles": [{ "id": "tt2", "tier": "S" }, { "id": "tt1", "tier": "C" }] });
    app.put(ANNA, "/tiers", list).await.ok();
    let own = app.get(ANNA, "/tiers").await.ok();
    assert_eq!(own["titles"][0]["id"], "tt2");
    assert_eq!(own["titles"][1]["name"], "The Movie");
    assert_eq!(own["share"], Value::Null);
    assert_eq!(app.get(BEN, "/tiers").await.ok()["titles"], json!([]));

    let share = app.put(ANNA, "/tiers/share", Value::Null).await.ok()["share"].clone();
    let path = format!("/shared-tiers/{}", share.as_str().unwrap());
    let shown = app.get(BEN, &path).await.ok();
    assert_eq!(shown["name"], "anna");
    assert_eq!(shown["titles"], own["titles"]);
    // Changes show under the same link.
    let again = app.put(ANNA, "/tiers/share", Value::Null).await.ok();
    assert_eq!(again["share"], share);
    app.put(ANNA, "/tiers", json!({ "titles": [] })).await.ok();
    assert_eq!(app.get(BEN, &path).await.ok()["titles"], json!([]));

    app.delete(ANNA, "/tiers/share").await.ok();
    assert_eq!(app.get(BEN, &path).await.status, StatusCode::NOT_FOUND);
    let next = app.put(ANNA, "/tiers/share", Value::Null).await.ok();
    assert_ne!(next["share"], share);
}

#[tokio::test]
async fn only_played_titles_can_be_placed_and_once() {
    let app = TestApp::new().await;
    watch(&app).await;
    for bad in [
        json!([{ "id": "tt9", "tier": "S" }]),
        json!([{ "id": "tt1", "tier": "S" }, { "id": "tt1", "tier": "A" }]),
    ] {
        let reply = app.put(ANNA, "/tiers", json!({ "titles": bad })).await;
        assert_eq!(reply.code(), "validation_failed");
    }
    let made_up = json!({ "titles": [{ "id": "tt1", "tier": "Z" }] });
    assert_eq!(
        app.put(ANNA, "/tiers", made_up).await.code(),
        "invalid_body"
    );
}
