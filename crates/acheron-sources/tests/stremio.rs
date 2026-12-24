#![allow(clippy::unwrap_used)]

mod common;

use std::time::{Duration, Instant};

use acheron_core::CoreError;
use acheron_core::config::{AioStreamsConfig, MetadataConfig};
use acheron_core::media::{CatalogQuery, MediaKind};
use acheron_core::ports::Metadata;
use acheron_sources::{StremioMetadata, http_client};
use common::Fake;
use serde_json::{Value, json};
use tokio::time::timeout;
use url::Url;

const MANIFEST: &str = include_str!("fixtures/manifest.json");
const MOVIE_TOP: &str = include_str!("fixtures/movie_top.json");
const SERIES_SEARCH: &str = include_str!("fixtures/series_search_dark.json");
const MOVIE: &str = include_str!("fixtures/movie_tt1254207.json");
const SERIES: &str = include_str!("fixtures/series_tt0944947.json");

fn metadata(addons: Vec<Url>, aiostreams: &AioStreamsConfig) -> StremioMetadata {
    let config = MetadataConfig {
        addons,
        timeout_secs: 1,
        ..MetadataConfig::default()
    };
    StremioMetadata::new(&http_client().unwrap(), &config, aiostreams).unwrap()
}

async fn cinemeta() -> (Fake, StremioMetadata) {
    let fake = Fake::start().await;
    fake.answer("/manifest.json", 200, MANIFEST);
    let metadata = metadata(
        vec![fake.at("/manifest.json")],
        &AioStreamsConfig::default(),
    );
    (fake, metadata)
}

async fn catalog_id(metadata: &StremioMetadata, name: &str) -> String {
    let catalogs = metadata.catalogs().await.unwrap();
    catalogs.into_iter().find(|c| c.name == name).unwrap().id
}

fn page(skip: u32) -> CatalogQuery {
    CatalogQuery { genre: None, skip }
}

fn metas(ids: &[&str]) -> Value {
    let metas: Vec<_> = ids
        .iter()
        .map(|id| json!({ "id": id, "type": "movie", "name": format!("Name {id}") }))
        .collect();
    json!({ "metas": metas })
}

#[tokio::test]
async fn catalogs_of_cinemeta() {
    let (fake, metadata) = cinemeta().await;
    let catalogs = metadata.catalogs().await.unwrap();
    let names: Vec<_> = catalogs.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Popular movies",
            "Popular series",
            "New movies",
            "New series",
            "Featured movies",
            "Featured series"
        ]
    );
    let popular = &catalogs[0];
    // com.linvo.cinemeta/movie/top
    assert_eq!(popular.id, "Y29tLmxpbnZvLmNpbmVtZXRhL21vdmllL3RvcA");
    assert!(popular.searchable && popular.paged && !popular.genre_required);
    assert!(catalogs[2].genre_required && !catalogs[2].searchable);
    assert_eq!(popular.genres.len(), 3);

    metadata.catalogs().await.unwrap();
    assert_eq!(fake.requests("/manifest.json").len(), 1);
}

#[tokio::test]
async fn pages_follow_redirects_and_know_the_next_one() {
    let (fake, metadata) = cinemeta().await;
    let other = Fake::start().await;
    other.answer("/top/movie.json", 200, MOVIE_TOP);
    fake.answer(
        "/catalog/movie/top.json",
        307,
        other.at("/top/movie.json").as_str(),
    );
    fake.json(
        "/catalog/movie/top/genre=Action&skip=3.json",
        &json!({ "metas": [{ "id": "tt5", "name": "Last" }, { "name": "broken" }, 5], "hasMore": false }),
    );
    let id = catalog_id(&metadata, "Popular movies").await;

    let first = metadata.catalog(&id, &page(0)).await.unwrap();
    assert_eq!(first.items.len(), 3);
    assert_eq!(first.next_skip, Some(3));
    assert_eq!(first.items[0].name, "Ray Gunn");
    assert_eq!(first.items[0].rating, None);
    assert!(first.items[0].poster.is_some());

    let query = CatalogQuery {
        genre: Some("Action".into()),
        skip: 3,
    };
    let last = metadata.catalog(&id, &query).await.unwrap();
    assert_eq!(last.items.len(), 1);
    assert_eq!(last.next_skip, None);

    metadata.catalog(&id, &page(0)).await.unwrap();
    assert_eq!(fake.requests("/catalog/movie/top.json").len(), 1);
}

#[tokio::test]
async fn paging_ends_when_the_addon_repeats_itself() {
    let (fake, metadata) = cinemeta().await;
    let same = metas(&["tt1", "tt2"]);
    fake.json("/catalog/movie/top.json", &same);
    fake.json("/catalog/movie/top/skip=2.json", &same);
    let id = catalog_id(&metadata, "Popular movies").await;
    let first = metadata.catalog(&id, &page(0)).await.unwrap();
    assert_eq!(first.next_skip, Some(2));
    let second = metadata.catalog(&id, &page(2)).await.unwrap();
    assert_eq!(second.items.len(), 0);
    assert_eq!(second.next_skip, None);
}

#[tokio::test]
async fn wrong_catalog_requests_are_refused() {
    let (_fake, metadata) = cinemeta().await;
    let new = catalog_id(&metadata, "New movies").await;
    assert!(matches!(
        metadata.catalog(&new, &page(0)).await,
        Err(CoreError::Invalid(_))
    ));
    let query = CatalogQuery {
        genre: Some("../x".into()),
        skip: 0,
    };
    assert!(matches!(
        metadata.catalog(&new, &query).await,
        Err(CoreError::Invalid(_))
    ));
    assert!(matches!(
        metadata.catalog("nope", &page(0)).await,
        Err(CoreError::NotFound(_))
    ));
}

#[tokio::test]
async fn search_ranks_names_and_survives_a_failing_catalog() {
    let (fake, metadata) = cinemeta().await;
    fake.answer("/catalog/series/top/search=dark.json", 200, SERIES_SEARCH);
    fake.json(
        "/catalog/movie/top/search=dark.json",
        &json!({ "metas": [
            { "id": "tt1", "type": "movie", "name": "The Dark Knight" },
            { "id": "tt2", "type": "movie", "name": "Dark City" },
            { "id": "tt5753856", "type": "movie", "name": "Duplicate" },
        ]}),
    );
    let found = metadata.search("  DARK ").await.unwrap();
    let names: Vec<_> = found.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Dark",
            "Dark City",
            "Dark Matter",
            "Dark Winds",
            "The Dark Knight",
            "The Terminal List: Dark Wolf"
        ]
    );
    assert_eq!(metadata.search(" ").await.unwrap().len(), 0);

    fake.json("/catalog/movie/top/search=one.json", &metas(&["tt9"]));
    assert_eq!(metadata.search("one").await.unwrap().len(), 1);
    assert!(metadata.search("nothing works").await.is_err());
}

#[tokio::test]
async fn titles_of_cinemeta() {
    let (fake, metadata) = cinemeta().await;
    fake.answer("/meta/movie/tt1254207.json", 200, MOVIE);
    fake.answer("/meta/series/tt0944947.json", 200, SERIES);
    fake.json(
        "/meta/movie/tt99.json",
        &json!({ "meta": { "id": "tt99", "type": "movie" } }),
    );

    let movie = metadata.title(MediaKind::Movie, "tt1254207").await.unwrap();
    assert_eq!(movie.summary.name, "Big Buck Bunny");
    assert_eq!(movie.summary.year.as_deref(), Some("2008"));
    assert_eq!(movie.summary.rating, Some(6.8));
    assert_eq!(movie.directors, ["Sacha Goedegebure"]);
    assert_eq!(movie.trailer.as_deref(), Some("yUQM7H4Swgw"));
    assert!(movie.cast.is_empty() && movie.episodes.is_empty());

    let series = metadata
        .title(MediaKind::Series, "tt0944947")
        .await
        .unwrap();
    assert_eq!(series.summary.year.as_deref(), Some("2011-2019"));
    assert_eq!(series.cast.len(), 3);
    assert_eq!(series.directors.len(), 0);
    let order: Vec<_> = series
        .episodes
        .iter()
        .map(|e| (e.season, e.episode))
        .collect();
    assert_eq!(order, [(1, 1), (1, 2), (2, 1), (2, 2), (8, 6), (0, 1)]);
    assert_eq!(series.episodes[0].video_id, "tt0944947:1:1");
    assert!(series.episodes[0].overview.is_some());
    assert!(series.episodes[0].released_at.is_some());

    for unknown in ["tt99", "tt404", "kitsu:1", ""] {
        assert!(
            matches!(
                metadata.title(MediaKind::Movie, unknown).await,
                Err(CoreError::NotFound(_))
            ),
            "{unknown}"
        );
    }
    assert!(fake.requests("/meta/movie/kitsu").is_empty());
}

#[tokio::test]
async fn a_dead_addon_does_not_break_the_others() {
    let dead = Fake::start().await;
    dead.delay(Duration::from_secs(5));
    let (fake, _) = cinemeta().await;
    fake.answer("/meta/movie/tt1254207.json", 200, MOVIE);
    let both = metadata(
        vec![dead.at("/manifest.json"), fake.at("/manifest.json")],
        &AioStreamsConfig::default(),
    );
    assert_eq!(both.catalogs().await.unwrap().len(), 6);
    assert!(both.title(MediaKind::Movie, "tt1254207").await.is_ok());
    // An unknown catalog may be one of the dead addon.
    assert!(matches!(
        both.catalog("x", &page(0)).await,
        Err(CoreError::Upstream(_))
    ));
    assert_eq!(dead.requests("/").len(), 1);

    let alone = metadata(
        vec![dead.at("/manifest.json")],
        &AioStreamsConfig::default(),
    );
    match alone.catalogs().await {
        Err(CoreError::Upstream(message)) => assert!(message.contains("in time"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_hanging_addon_does_not_hide_the_others_from_impatient_callers() {
    let hanging = Fake::start().await;
    hanging.delay(Duration::from_secs(60));
    let (fake, _) = cinemeta().await;
    fake.json("/catalog/movie/top.json", &metas(&["tt1"]));
    let config = MetadataConfig {
        addons: vec![hanging.at("/manifest.json"), fake.at("/manifest.json")],
        ..MetadataConfig::default()
    };
    let metadata = StremioMetadata::new(
        &http_client().unwrap(),
        &config,
        &AioStreamsConfig::default(),
    )
    .unwrap();
    let start = Instant::now();

    let cancelled = timeout(Duration::from_millis(50), metadata.catalogs()).await;
    assert!(cancelled.is_err());
    while start.elapsed() < Duration::from_millis(4500) {
        let catalogs = timeout(Duration::from_secs(3), metadata.catalogs())
            .await
            .expect("waits for the hanging addon")
            .unwrap();
        assert_eq!(catalogs.len(), 6);
        // A known catalog does not wait at all.
        let page = timeout(
            Duration::from_secs(1),
            metadata.catalog(&catalogs[0].id, &page(0)),
        )
        .await
        .expect("waits for the hanging addon")
        .unwrap();
        assert_eq!(page.items.len(), 1);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // The failure is recorded although nobody waited for it: no further request, no delay.
    timeout(Duration::from_millis(500), metadata.catalogs())
        .await
        .expect("the failure was not recorded")
        .unwrap();
    assert_eq!(hanging.requests("/").len(), 1);
}

#[tokio::test]
async fn an_outdated_manifest_is_used_while_the_new_one_loads() {
    let fake = Fake::start().await;
    fake.answer("/manifest.json", 200, MANIFEST);
    let config = MetadataConfig {
        addons: vec![fake.at("/manifest.json")],
        cache_secs: 0,
        ..MetadataConfig::default()
    };
    let metadata = StremioMetadata::new(
        &http_client().unwrap(),
        &config,
        &AioStreamsConfig::default(),
    )
    .unwrap();
    metadata.catalogs().await.unwrap();
    fake.delay(Duration::from_secs(60));
    let catalogs = timeout(Duration::from_millis(500), metadata.catalogs()).await;
    assert_eq!(catalogs.unwrap().unwrap().len(), 6);
}

fn token(fake: &Fake, token: &str) {
    fake.json(
        "/api/v1/user",
        &json!({ "success": true, "data": { "userData": {}, "encryptedPassword": token } }),
    );
    fake.json(
        &format!("/stremio/user-1/{token}/manifest.json"),
        &json!({
            "id": "aio.1", "name": "AIO", "types": ["anime"],
            "resources": [{ "name": "meta", "types": ["anime"], "idPrefixes": ["kitsu:"] }],
            "catalogs": [{ "id": "a.trending", "type": "anime", "name": "Trending" }]
        }),
    );
}

#[tokio::test]
async fn aiostreams_catalogs_survive_a_new_token() {
    let fake = Fake::start().await;
    token(&fake, "old");
    let aiostreams = AioStreamsConfig {
        url: Some(fake.url.clone()),
        uuid: "user-1".into(),
        password: "secret".into(),
        ..AioStreamsConfig::default()
    };
    let metadata = metadata(Vec::new(), &aiostreams);
    let catalogs = metadata.catalogs().await.unwrap();
    assert_eq!(catalogs[0].name, "Trending anime");
    assert_eq!(catalogs[0].kind, MediaKind::Series);

    // The instance got a new secret key: it answers 200 with an error as title.
    token(&fake, "new");
    fake.json(
        "/stremio/user-1/old/catalog/anime/a.trending.json",
        &json!({ "metas": [{ "id": "aiostreamserror.%7B%7D", "type": "movie",
                             "name": "[❌] AIOStreams - Error", "description": "Invalid password" }] }),
    );
    fake.json(
        "/stremio/user-1/new/catalog/anime/a.trending.json",
        &json!({ "metas": [{ "id": "kitsu:1", "type": "anime", "name": "Cowboy Bebop" }] }),
    );
    let page = metadata.catalog(&catalogs[0].id, &page(0)).await.unwrap();
    assert_eq!(page.items[0].id, "kitsu:1");
    assert_eq!(page.items[0].kind, MediaKind::Series);
    assert_eq!(page.next_skip, None);

    fake.json(
        "/stremio/user-1/new/meta/anime/kitsu%3A1.json",
        &json!({ "meta": { "id": "kitsu:1", "type": "anime", "name": "Cowboy Bebop",
                           "releaseInfo": "1998–", "videos": [{ "id": "kitsu:1:1", "episode": 1 }] } }),
    );
    let title = metadata.title(MediaKind::Series, "kitsu:1").await.unwrap();
    assert_eq!(title.summary.year.as_deref(), Some("since 1998"));
    assert_eq!(title.episodes[0].video_id, "kitsu:1:1");
}
