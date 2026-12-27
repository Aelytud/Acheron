use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::support::{ANNA, As, BEN, Reply, TestApp, request};

async fn call(
    app: &TestApp,
    who: As<'_>,
    person: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Reply {
    let mut request = request(who, method, path, body);
    let cookie = format!("theme=dark; acheron_person={person}");
    request
        .headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    app.send(request).await
}

async fn add(app: &TestApp, name: &str) -> String {
    let body = json!({ "name": name, "color": 1 });
    let person = app.post(ANNA, "/people", body).await.ok();
    person["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn each_person_has_a_list_of_their_own() {
    let app = TestApp::new().await;
    app.put(ANNA, "/watchlist/movie/tt1", Value::Null)
        .await
        .ok();
    let kim = add(&app, " Kim ").await;

    let people = app.get(ANNA, "/people").await.ok();
    assert_eq!(people["items"][0]["name"], "anna");
    assert_eq!(people["items"][1]["name"], "Kim");
    assert_eq!(people["current"], json!(Uuid::nil()));
    assert_eq!(people["max"], 6);

    let list = async |who, person: &str| {
        let reply = call(&app, who, person, Method::GET, "/watchlist", None).await;
        reply.ok()["items"].as_array().unwrap().len()
    };
    assert_eq!(list(ANNA, &kim).await, 0);
    assert_eq!(list(ANNA, &Uuid::nil().to_string()).await, 1);
    // Nobody gets anywhere with the id of someone else or a made-up one.
    for unknown in [Uuid::new_v4().to_string(), "../kim".to_owned()] {
        assert_eq!(list(ANNA, &unknown).await, 1);
    }
    let path = "/watchlist/movie/tt1";
    call(&app, BEN, &kim, Method::PUT, path, None).await.ok();
    assert_eq!(list(ANNA, &kim).await, 0);
    assert_eq!(
        app.get(BEN, "/watchlist").await.ok()["items"][0]["title"]["id"],
        "tt1"
    );

    call(&app, ANNA, &kim, Method::PUT, path, None).await.ok();
    app.delete(ANNA, path).await.ok();
    assert_eq!((list(ANNA, &kim).await, list(ANNA, "").await), (1, 0));
    app.delete(ANNA, &format!("/people/{kim}")).await.ok();
    assert_eq!(list(ANNA, &kim).await, 0);
}

#[tokio::test]
async fn people_are_limited_and_checked() {
    let app = TestApp::new().await;
    let kim = add(&app, "Kim").await;
    for name in ["B", "C", "D", "E"] {
        add(&app, name).await;
    }
    let body = json!({ "name": "F", "color": 1 });
    let full = app.post(ANNA, "/people", body.clone()).await;
    assert_eq!(full.status, StatusCode::CONFLICT);

    for bad in [
        json!({ "name": "  ", "color": 1 }),
        json!({ "name": "x".repeat(31), "color": 1 }),
        json!({ "name": "Kim", "color": 6 }),
    ] {
        let path = format!("/people/{kim}");
        assert_eq!(app.put(ANNA, &path, bad).await.code(), "validation_failed");
    }
    // The first person can be renamed but not removed.
    let first = format!("/people/{}", Uuid::nil());
    app.put(ANNA, &first, body.clone()).await.ok();
    assert_eq!(app.get(ANNA, "/people").await.ok()["items"][0]["name"], "F");
    assert_eq!(app.delete(ANNA, &first).await.code(), "not_found");

    let foreign = format!("/people/{kim}");
    assert_eq!(app.put(BEN, &foreign, body).await.code(), "not_found");
    assert_eq!(app.delete(BEN, &foreign).await.code(), "not_found");
    assert_eq!(
        app.get(ANNA, "/people").await.ok()["items"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
}

#[tokio::test]
async fn what_is_played_counts_for_who_started_it() {
    let app = TestApp::new().await;
    let kim = add(&app, "Kim").await;
    let body = json!({ "kind": "movie", "titleId": "tt1", "videoId": "tt1" });
    let session = call(&app, ANNA, &kim, Method::POST, "/playback", Some(body))
        .await
        .ok();
    // Another tab has changed the person meanwhile.
    let path = format!("/playback/{}/progress", session["id"].as_str().unwrap());
    let report = json!({ "positionSecs": 600, "durationSecs": 7200, "paused": false });
    app.post(ANNA, &path, report).await.ok();
    let history = async |person: &str| {
        let reply = call(&app, ANNA, person, Method::GET, "/history", None).await;
        reply.ok()["items"].as_array().unwrap().len()
    };
    assert_eq!((history("").await, history(&kim).await), (0, 1));
}
