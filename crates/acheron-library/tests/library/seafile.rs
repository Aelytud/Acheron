//! A Seafile library next to the folders.

use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

use acheron_core::CoreError;
use acheron_core::config::SeafileConfig;
use acheron_core::media::{LibraryFile, MediaKind::Movie};
use acheron_core::playback::PlaybackInput;
use acheron_core::ports::Library as _;
use acheron_library::{LibraryService, Seafile};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::fakes::{Fixture, title};

const REPO: &str = "7b2d8f7a-0000-4000-8000-000000000001";

/// Folder, name and size.
type RemoteFile = (&'static str, &'static str, u64);

#[derive(Clone, Default)]
struct FakeSeafile {
    files: Arc<Mutex<Vec<RemoteFile>>>,
    /// Answers with this status instead, unless it is 0.
    failure: Arc<AtomicU16>,
}

type Answer = Result<Json<Value>, StatusCode>;

impl FakeSeafile {
    fn check(&self, headers: &HeaderMap) -> Result<(), StatusCode> {
        if headers["authorization"] != "Bearer secret" {
            return Err(StatusCode::FORBIDDEN);
        }
        match self.failure.load(Ordering::SeqCst) {
            0 => Ok(()),
            status => Err(StatusCode::from_u16(status).unwrap()),
        }
    }

    async fn serve(&self) -> SeafileConfig {
        let app = Router::new()
            .route("/api/v2.1/via-repo-token/repo-info/", get(info))
            .route("/api/v2.1/via-repo-token/dir/", get(list))
            .with_state(self.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        SeafileConfig {
            url: Some(url.parse().unwrap()),
            token: "secret".into(),
            name: "Media".into(),
        }
    }
}

async fn info(State(seafile): State<FakeSeafile>, headers: HeaderMap) -> Answer {
    seafile.check(&headers)?;
    Ok(Json(json!({ "repo_id": REPO, "repo_name": "Media" })))
}

async fn list(
    State(seafile): State<FakeSeafile>,
    headers: HeaderMap,
    Query(query): Query<Vec<(String, String)>>,
) -> Answer {
    seafile.check(&headers)?;
    assert!(query.contains(&("recursive".into(), "1".into())));
    let mut entries = vec![json!({
        "type": "dir", "id": "0", "name": "Movies", "parent_dir": "/",
        "mtime": "2026-12-24T01:00:00+01:00",
    })];
    entries.extend(
        seafile
            .files
            .lock()
            .unwrap()
            .iter()
            .map(|(dir, name, size)| {
                json!({
                    "type": "file", "id": "1", "name": name, "parent_dir": dir, "size": size,
                    "mtime": "2026-12-24T01:00:00+01:00", "modifier_name": "Someone",
                })
            }),
    );
    Ok(Json(json!({ "dirent_list": entries })))
}

fn with_seafile(f: &Fixture, config: &SeafileConfig) -> LibraryService {
    LibraryService::new(
        &f.config,
        Seafile::new(config).unwrap(),
        f.store.clone(),
        f.metadata.clone(),
        f.player.clone(),
    )
}

#[tokio::test]
async fn files_of_seafile_are_listed_matched_and_played() {
    let seafile = FakeSeafile::default();
    *seafile.files.lock().unwrap() = vec![
        ("/Movies", "Über uns #1? (2019).mkv", 900),
        ("/Movies", "cover.jpg", 10),
        ("/Movies", "empty.mkv", 0),
        ("/Movies/Sample", "a.mkv", 10),
        ("/Movies", "a-sample.mkv", 10),
        ("/.hidden", "b.mkv", 10),
    ];
    let mut f = Fixture::new();
    f.know([title(Movie, "tt1", "Über uns #1?", "2019", &[])]);
    f.add("Movies/Local (2001).mkv", 1);
    f.library = with_seafile(&f, &seafile.serve().await);

    let status = f.scan().await;
    assert_eq!(status.errors, Vec::<String>::new());
    assert_eq!(status.added, 2);
    let file = f.file("Movies/Über uns #1? (2019).mkv").await;
    assert_eq!((file.folder.as_str(), file.size_bytes), ("Media", 900));
    assert_eq!(file.title_id.as_deref(), Some("tt1"));
    assert_eq!(file.duration_secs, Some(60.0));

    let PlaybackInput::Remote { url, headers } = f.library.resolve(&file).await.unwrap() else {
        panic!("Seafile files are remote");
    };
    assert_eq!(
        (url.path(), url.query()),
        (
            format!("/seafhttp/repos/{REPO}/files/Movies/%C3%9Cber%20uns%20%231%3F%20(2019).mkv")
                .as_str(),
            Some("op=download")
        )
    );
    assert_eq!(headers, [("Authorization".into(), "Token secret".into())]);
    for path in ["../other", "Movies/../../x.mkv", "Movies//x.mkv", ""] {
        let file = LibraryFile {
            path: path.into(),
            ..file.clone()
        };
        let result = f.library.resolve(&file).await;
        assert!(matches!(result, Err(CoreError::NotFound(_))), "{path}");
    }
}

#[tokio::test]
async fn an_outage_of_seafile_keeps_its_files_and_the_folders_work() {
    let seafile = FakeSeafile::default();
    *seafile.files.lock().unwrap() = vec![("/Movies", "a.mkv", 900)];
    let mut f = Fixture::new();
    f.library = with_seafile(&f, &seafile.serve().await);
    f.scan().await;

    f.add("Movies/Local (2001).mkv", 1);
    for (status, text) in [(502, "error 502"), (403, "refused the API token")] {
        seafile.failure.store(status, Ordering::SeqCst);
        let scan = f.scan().await;
        assert_eq!(scan.errors.len(), 1);
        assert!(scan.errors[0].contains(text), "{}", scan.errors[0]);
        assert_eq!(scan.removed, 0);
        assert_eq!(f.paths().await.len(), 2);
    }

    // An empty answer looks like an outage too; a file that is gone next to others does not.
    seafile.failure.store(0, Ordering::SeqCst);
    seafile.files.lock().unwrap().clear();
    assert_eq!(f.scan().await.removed, 0);
    *seafile.files.lock().unwrap() = vec![("/Movies", "b.mkv", 901)];
    assert_eq!(f.scan().await.removed, 1);
}
