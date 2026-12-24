use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::{ANNA, As, BEN, TestApp, WATCH};

#[tokio::test]
async fn tokens_have_the_json_of_the_kit() {
    let app = TestApp::new().await;
    let body = json!({ "name": " script ", "scopes": ["media.watch"], "expiresInDays": 30 });
    let reply = app.post(ANNA, "/tokens", body).await;
    assert_eq!(reply.status, StatusCode::CREATED);
    let token = reply.json["token"].as_str().unwrap();
    let record = &reply.json["record"];
    assert_eq!(record["name"], "script");
    assert_eq!(record["subject"], "uid-anna");
    assert_eq!(record["username"], "anna");
    assert_eq!(record["scopes"], json!(["media.watch"]));
    assert!(token.starts_with(record["tokenPrefix"].as_str().unwrap()));
    assert!(record["expiresAt"].is_string());

    let list = app.get(ANNA, "/tokens").await;
    assert!(!list.text.contains(token));
    assert_eq!(list.json["tokens"][0]["id"], record["id"]);
    assert_eq!(list.json["tokens"][0]["scopes"], json!(["media.watch"]));
    assert_eq!(list.json["tokens"][0]["lastUsedAt"], Value::Null);
}

#[tokio::test]
async fn scopes_limit_a_token() {
    let app = TestApp::new().await;
    let create = async |scopes: Value| -> String {
        let body = json!({ "name": "t", "scopes": scopes, "expiresInDays": null });
        let created = app.post(ANNA, "/tokens", body).await.ok();
        created["token"].as_str().unwrap().to_owned()
    };
    let limited = create(json!(["media.watch"])).await;
    let full = create(Value::Null).await;

    app.get(As::Token(&limited), "/watchlist").await.ok();
    let denied = app.get(As::Token(&limited), "/library/files").await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    app.get(As::Token(&full), "/library/files").await.ok();
    // Everything the owner may do, not more.
    let denied = app.get(As::Token(&full), "/status").await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);

    let minted = app
        .post(As::Token(&full), "/tokens", json!({ "name": "more" }))
        .await;
    assert_eq!(minted.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_token_acts_as_its_owner_until_it_is_revoked() {
    let app = TestApp::new().await;
    app.put(ANNA, "/watchlist/movie/tt1", Value::Null)
        .await
        .ok();
    let created = app.post(ANNA, "/tokens", json!({ "name": "t" })).await.ok();
    let token = As::Token(created["token"].as_str().unwrap());
    let list = app.get(token, "/watchlist").await.ok();
    assert_eq!(list["items"][0]["title"]["id"], "tt1");

    let path = format!("/tokens/{}", created["record"]["id"].as_str().unwrap());
    assert_eq!(app.delete(BEN, &path).await.status, StatusCode::NOT_FOUND);
    assert_eq!(app.delete(ANNA, &path).await.status, StatusCode::NO_CONTENT);
    let reply = app.get(token, "/watchlist").await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn token_requests_are_checked() {
    let app = TestApp::new().await;
    for bad in [
        json!({ "name": " " }),
        json!({ "name": "x".repeat(65) }),
        json!({ "name": "t", "expiresInDays": 0 }),
        json!({ "name": "t", "expiresInDays": 4000 }),
        json!({ "name": "t", "scopes": [] }),
        json!({ "name": "t", "scopes": ["media.fly"] }),
    ] {
        let reply = app.post(ANNA, "/tokens", bad.clone()).await;
        assert_eq!(reply.code(), "validation_failed", "{bad}");
    }
    let guest = As::User("guest", WATCH);
    let more = json!({ "name": "t", "scopes": ["library.read"] });
    let reply = app.post(guest, "/tokens", more).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
}
