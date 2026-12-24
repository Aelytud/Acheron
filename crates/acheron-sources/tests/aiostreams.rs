#![allow(clippy::unwrap_used)]

mod common;

use std::time::Duration;

use acheron_core::CoreError;
use acheron_core::config::AioStreamsConfig;
use acheron_core::media::MediaKind;
use acheron_core::ports::StreamSource;
use acheron_core::stream::StreamLocation;
use acheron_sources::{AioStreams, http_client};
use common::Fake;
use serde_json::{Value, json};

const MOVIE: &str = "/api/v1/search?type=movie&id=tt1254207";

fn config(fake: &Fake) -> AioStreamsConfig {
    AioStreamsConfig {
        url: Some(fake.url.clone()),
        uuid: "user-1".into(),
        password: "pass:word".into(),
        timeout_secs: 1,
        ..AioStreamsConfig::default()
    }
}

fn source(config: &AioStreamsConfig) -> AioStreams {
    AioStreams::new(&http_client().unwrap(), config).unwrap()
}

fn status(fake: &Fake, public_url: &str) {
    fake.json(
        "/api/v1/status",
        &json!({ "success": true, "data": { "version": "2.38.1", "settings": { "baseUrl": public_url } } }),
    );
}

fn results(fake: &Fake, target: &str, results: &Value, errors: &Value) {
    fake.json(
        target,
        &json!({ "success": true, "detail": null, "error": null,
                 "data": { "results": results, "errors": errors, "filtered": 0, "statistics": [] } }),
    );
}

async fn error_text(source: &AioStreams) -> String {
    match source.streams(MediaKind::Movie, "tt1254207").await {
        Err(CoreError::Upstream(message)) => message,
        other => panic!("expected an upstream error, got {other:?}"),
    }
}

#[tokio::test]
async fn results_become_streams_in_order() {
    let fake = Fake::start().await;
    status(&fake, "https://aio.example.org");
    results(
        &fake,
        MOVIE,
        &json!([
            {
                "url": "https://aio.example.org/api/v1/proxy/abc?x=1", "type": "debrid",
                "filename": "Movie.2160p.mkv", "size": 5_000_000_000_u64, "addon": "Comet",
                "service": "torbox", "cached": true, "bingeGroup": "g1",
                "requestHeaders": { "Referer": "https://site/", "X-Bad": "a\r\nInjected: 1", "Host": "h" },
                "subtitles": [
                    { "id": "1", "url": "/subs/1.srt", "lang": "deu" },
                    { "id": "2", "url": "file:///etc/passwd", "lang": "eng" }
                ],
                "parsedFile": {
                    "resolution": "2160p", "quality": "BluRay", "encode": "HEVC",
                    "visualTags": ["HDR10", "Unknown"], "audioTags": ["TrueHD"],
                    "audioChannels": ["7.1"], "languages": ["German", "Unknown"]
                }
            },
            { "url": null, "nzbUrl": "https://indexer/x.nzb", "type": "usenet" },
            { "url": "magnet:?xt=urn:btih:1", "type": "p2p" },
            { "url": "/api/v1/usenet/stream/t/file.mkv", "folderName": "Folder", "parsedFile": { "resolution": "Unknown" } },
            { "url": "https://cdn.example.net/v.mp4", "cached": false }
        ]),
        &json!([{ "title": "[❌] Torrentio", "description": "GET https://user:key@torrentio/x failed" }]),
    );
    let source = source(&config(&fake));
    let list = source.streams(MediaKind::Movie, "tt1254207").await.unwrap();

    let urls: Vec<_> = list
        .streams
        .iter()
        .map(|stream| match &stream.location {
            StreamLocation::Remote { url, .. } => url.to_string(),
            StreamLocation::Library { .. } => unreachable!(),
        })
        .collect();
    assert_eq!(
        urls,
        [
            fake.at("/api/v1/proxy/abc?x=1").to_string(),
            fake.at("/api/v1/usenet/stream/t/file.mkv").to_string(),
            "https://cdn.example.net/v.mp4".to_owned(),
        ]
    );
    assert_eq!(list.errors, ["Torrentio: GET [removed] failed"]);

    let first = &list.streams[0];
    assert_eq!(first.info.resolution.as_deref(), Some("2160p"));
    assert_eq!(first.info.visual_tags, ["HDR10"]);
    assert_eq!(first.info.audio_tags, ["TrueHD", "7.1"]);
    assert_eq!(first.info.languages, ["German"]);
    assert_eq!(first.info.size_bytes, Some(5_000_000_000));
    assert_eq!(first.info.cached, Some(true));
    let StreamLocation::Remote { headers, .. } = &first.location else {
        unreachable!()
    };
    assert_eq!(headers.len(), 1);
    assert_eq!(headers["Referer"], "https://site/");
    assert_eq!(first.subtitles.len(), 1);
    assert_eq!(first.subtitles[0].url, fake.at("/subs/1.srt"));
    assert_eq!(list.streams[1].info.filename.as_deref(), Some("Folder"));
    assert_eq!(list.streams[1].info.resolution, None);

    for stream in &list.streams {
        assert_eq!(&source.resolve(&stream.info.id).await.unwrap(), stream);
    }
    assert!(matches!(
        source.resolve("unknown").await,
        Err(CoreError::NotFound(_))
    ));

    let request = &fake.requests("/api/v1/search")[0];
    // user-1:pass:word
    assert_eq!(
        request.authorization.as_deref(),
        Some("Basic dXNlci0xOnBhc3M6d29yZA==")
    );
    assert!(request.user_agent.as_ref().unwrap().starts_with("Acheron/"));
}

#[tokio::test]
async fn lists_are_reused_and_concurrent_requests_share_one_search() {
    let fake = Fake::start().await;
    fake.delay(Duration::from_millis(100));
    results(
        &fake,
        MOVIE,
        &json!([{ "url": "https://cdn/v.mp4" }]),
        &json!([]),
    );
    let source = source(&config(&fake));
    let (a, b) = tokio::join!(
        source.streams(MediaKind::Movie, "tt1254207"),
        source.streams(MediaKind::Movie, "tt1254207")
    );
    let c = source.streams(MediaKind::Movie, "tt1254207").await.unwrap();
    assert_eq!(a.unwrap(), c);
    assert_eq!(b.unwrap(), c);
    assert_eq!(fake.requests("/api/v1/search").len(), 1);
}

#[tokio::test]
async fn streams_resolve_even_without_list_cache() {
    let fake = Fake::start().await;
    results(
        &fake,
        MOVIE,
        &json!([{ "url": "https://cdn/v.mp4" }]),
        &json!([]),
    );
    let source = source(&AioStreamsConfig {
        cache_secs: 0,
        ..config(&fake)
    });
    let first = source.streams(MediaKind::Movie, "tt1254207").await.unwrap();
    source.streams(MediaKind::Movie, "tt1254207").await.unwrap();
    assert_eq!(fake.requests("/api/v1/search").len(), 2);
    assert!(source.resolve(&first.streams[0].info.id).await.is_ok());
}

#[tokio::test]
async fn a_list_without_playable_sources_says_so() {
    let fake = Fake::start().await;
    results(
        &fake,
        MOVIE,
        &json!([{ "url": null, "infoHash": "a" }, { "url": null }]),
        &json!([]),
    );
    let list = source(&config(&fake))
        .streams(MediaKind::Movie, "tt1254207")
        .await
        .unwrap();
    assert_eq!(list.streams.len(), 0);
    assert_eq!(list.errors.len(), 1);
    assert!(list.errors[0].contains("(2)"), "{:?}", list.errors);
}

#[tokio::test]
async fn failures_are_explained_and_not_cached() {
    let fake = Fake::start().await;
    let source = source(&config(&fake));
    let failure = |code: &str, message: &str| {
        json!({ "success": false, "data": null, "error": { "code": code, "message": message } })
            .to_string()
    };
    for (status, body, expected) in [
        (
            400,
            failure("USER_INVALID_DETAILS", "Invalid UUID or password"),
            "credentials",
        ),
        (
            429,
            failure("RATE_LIMIT_EXCEEDED", "Too many"),
            "too many requests",
        ),
        (
            403,
            json!({ "error": "Search API is disabled", "success": false }).to_string(),
            "Search API is disabled",
        ),
        (502, "<html>".to_owned(), "error 502"),
        (200, "<html>".to_owned(), "does not understand"),
        (
            500,
            failure("X", "at https://secret/ boom"),
            "reported: at [removed] boom",
        ),
    ] {
        fake.answer(MOVIE, status, &body);
        let message = error_text(&source).await;
        assert!(message.contains(expected), "{message}");
        assert!(!message.contains("://"), "{message}");
    }
    results(
        &fake,
        MOVIE,
        &json!([{ "url": "https://cdn/v.mp4" }]),
        &json!([]),
    );
    assert!(source.streams(MediaKind::Movie, "tt1254207").await.is_ok());
}

#[tokio::test]
async fn slow_and_unreachable_instances_are_told_apart() {
    let fake = Fake::start().await;
    fake.delay(Duration::from_secs(5));
    assert!(
        error_text(&source(&config(&fake)))
            .await
            .contains("in time")
    );

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let gone = AioStreamsConfig {
        url: Some(url.parse().unwrap()),
        ..config(&fake)
    };
    let message = error_text(&source(&gone)).await;
    assert_eq!(message, "AIOStreams cannot be reached");
}

const USER: &str = "/api/v1/user";

fn accepted_user() -> Value {
    json!({ "success": true, "data": { "userData": { "apiKey": "private" }, "encryptedPassword": "t" } })
}

async fn check_error(source: &AioStreams) -> String {
    match source.check().await {
        Err(CoreError::Upstream(message)) => message,
        other => panic!("expected an upstream error, got {other:?}"),
    }
}

#[tokio::test]
async fn check_verifies_the_credentials_once_in_a_while() {
    let fake = Fake::start().await;
    status(&fake, "https://aio.example.org");
    fake.json(USER, &accepted_user());
    let source = source(&config(&fake));
    for _ in 0..3 {
        assert_eq!(source.check().await.unwrap(), "2.38.1");
    }
    let requests = fake.requests(USER);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].authorization.as_deref(),
        Some("Basic dXNlci0xOnBhc3M6d29yZA==")
    );
}

#[tokio::test]
async fn check_tells_wrong_credentials_from_a_rate_limit() {
    let fake = Fake::start().await;
    status(&fake, "https://aio.example.org");
    let source = source(&config(&fake));
    let refused = |code: &str| {
        json!({ "success": false, "data": null, "error": { "code": code, "message": "no" } })
            .to_string()
    };

    fake.answer(USER, 400, &refused("USER_INVALID_DETAILS"));
    fake.answer(MOVIE, 400, &refused("USER_INVALID_DETAILS"));
    let wrong = check_error(&source).await;
    assert!(wrong.contains("refused the credentials"), "{wrong}");
    assert_eq!(wrong, error_text(&source).await);

    for body in [refused("RATE_LIMIT_EXCEEDED"), String::new()] {
        fake.answer(USER, 429, &body);
        let limited = check_error(&source).await;
        assert!(limited.contains("too many requests"), "{limited}");
    }

    // A failure is not remembered.
    fake.json(USER, &accepted_user());
    assert_eq!(source.check().await.unwrap(), "2.38.1");
}

#[tokio::test]
async fn check_reports_a_disabled_search_api() {
    let fake = Fake::start().await;
    fake.json(
        "/api/v1/status",
        &json!({ "success": true, "data": { "version": "2.38.1", "settings": { "searchApiDisabled": true } } }),
    );
    let message = check_error(&source(&config(&fake))).await;
    assert!(message.contains("disabled"), "{message}");
}

#[tokio::test]
async fn without_credentials_nothing_is_configured() {
    let source = source(&AioStreamsConfig::default());
    assert!(!source.is_configured());
    assert!(matches!(
        source.streams(MediaKind::Movie, "tt1").await,
        Err(CoreError::Unavailable(_))
    ));
    assert!(matches!(
        source.check().await,
        Err(CoreError::Unavailable(_))
    ));
}
