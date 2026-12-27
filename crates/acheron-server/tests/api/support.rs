use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use acheron_core::access::{CATALOG, DEFAULT_ACCESS};
use acheron_core::media::{
    CatalogInfo, CatalogPage, CatalogQuery, Episode, FileMatch, Focus, LibraryFile, MediaKind,
    ScanStatus, TitleDetail, TitleSummary,
};
use acheron_core::playback::{
    Canvas, Frame, FrameShape, Look, MediaFacts, PlaybackInput, PlaybackMode, PlaybackRequest,
    SessionInfo, Shot,
};
use acheron_core::ports::{Library, MediaBody, Metadata, Player, Store, StreamSource};
use acheron_core::stream::{ResolvedStream, StreamInfo, StreamList, StreamLocation, StreamOrigin};
use acheron_core::{Config, CoreError, CoreResult};
use acheron_db::MemoryStore;
use acheron_server::{AppState, Canvases, Pool, Sessions, SourceCheck, StoreTokenVerifier, router};
use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use chrono::{DateTime, TimeDelta, Utc};
use kronos_rbac::{MemoryRbacStore, PermissionGroup, RbacService, RbacStore as _};
use serde_json::Value;
use tower::ServiceExt as _;
use uuid::Uuid;

use crate::openapi::Document;

/// Part of every upstream address; must never reach a client.
pub const SECRET: &str = "s3cret-upstream";

pub const WATCH: &[&str] = &["media.watch"];
pub const DEFAULT: &[&str] = &["media.watch", "library.read"];
pub const ALL: &[&str] = &[
    "media.watch",
    "library.read",
    "library.manage",
    "system.read",
    "rbac.read",
    "rbac.manage",
];

pub fn summary(id: &str, kind: MediaKind, name: &str) -> TitleSummary {
    TitleSummary {
        id: id.into(),
        kind,
        name: name.into(),
        poster: Some(format!("https://img.test/{id}.jpg")),
        background: Some(format!("https://img.test/{id}-bg.jpg")),
        logo: None,
        description: Some("About it".into()),
        year: Some("2020".into()),
        rating: None,
        genres: Vec::new(),
        traits: acheron_core::media::Traits::default(),
    }
}

pub fn detail(summary: TitleSummary, episodes: Vec<Episode>) -> TitleDetail {
    TitleDetail {
        summary,
        runtime: None,
        cast: Vec::new(),
        directors: Vec::new(),
        writers: Vec::new(),
        awards: None,
        released_at: None,
        country: None,
        trailer: None,
        episodes,
    }
}

fn episode(season: u32, number: u32, released_in_days: i64) -> Episode {
    Episode {
        video_id: format!("tt2:{season}:{number}"),
        season,
        episode: number,
        name: format!("Part {number}"),
        overview: None,
        thumbnail: None,
        released_at: Some(Utc::now() + TimeDelta::days(released_in_days)),
    }
}

fn catalog(id: &str, kind: MediaKind, name: &str, genre_required: bool) -> CatalogInfo {
    CatalogInfo {
        id: id.into(),
        kind,
        name: name.into(),
        genres: Vec::new(),
        genre_required,
        searchable: true,
        paged: true,
    }
}

pub struct FakeMetadata {
    pub down: Mutex<bool>,
    /// Titles never arrive.
    pub silent: Mutex<bool>,
    pub broken_catalog: Mutex<Option<String>>,
    pub titles: Mutex<HashMap<String, TitleDetail>>,
}

impl Default for FakeMetadata {
    /// `tt1` is a movie, `tt2` a series: S1E1, S1E2, S2E1 released, S2E2 not yet, one special.
    fn default() -> Self {
        let movie = detail(summary("tt1", MediaKind::Movie, "The Movie"), Vec::new());
        let series = detail(
            summary("tt2", MediaKind::Series, "The Series"),
            vec![
                episode(1, 1, -30),
                episode(1, 2, -20),
                episode(2, 1, -10),
                episode(2, 2, 10),
                episode(0, 1, -5),
            ],
        );
        Self {
            down: Mutex::new(false),
            silent: Mutex::new(false),
            broken_catalog: Mutex::new(None),
            titles: Mutex::new(HashMap::from([
                ("tt1".to_owned(), movie),
                ("tt2".to_owned(), series),
            ])),
        }
    }
}

impl FakeMetadata {
    fn check(&self) -> CoreResult<()> {
        if *self.down.lock().unwrap() {
            return Err(CoreError::Upstream("The catalog does not answer".into()));
        }
        Ok(())
    }

    fn summaries(&self, kind: MediaKind) -> Vec<TitleSummary> {
        let titles = self.titles.lock().unwrap();
        titles
            .values()
            .map(|t| t.summary.clone())
            .filter(|t| t.kind == kind)
            .collect()
    }
}

#[async_trait]
impl Metadata for FakeMetadata {
    async fn catalogs(&self) -> CoreResult<Vec<CatalogInfo>> {
        self.check()?;
        Ok(vec![
            catalog("movies", MediaKind::Movie, "Popular", false),
            catalog("series", MediaKind::Series, "Popular", false),
            catalog("genre", MediaKind::Movie, "By genre", true),
        ])
    }

    async fn catalog(&self, id: &str, query: &CatalogQuery) -> CoreResult<CatalogPage> {
        self.check()?;
        if self.broken_catalog.lock().unwrap().as_deref() == Some(id) {
            return Err(CoreError::Upstream("The catalog is broken".into()));
        }
        let kind = match id {
            "movies" => MediaKind::Movie,
            "series" => MediaKind::Series,
            _ => return Err(CoreError::NotFound("Catalog".into())),
        };
        Ok(CatalogPage {
            items: if query.skip == 0 {
                self.summaries(kind)
            } else {
                Vec::new()
            },
            next_skip: (query.skip == 0).then_some(1),
        })
    }

    async fn search(&self, query: &str) -> CoreResult<Vec<TitleSummary>> {
        self.check()?;
        let mut found = self.summaries(MediaKind::Movie);
        found.extend(self.summaries(MediaKind::Series));
        let query = query.to_lowercase();
        found.retain(|t| t.name.to_lowercase().contains(&query));
        Ok(found)
    }

    async fn title(&self, _: MediaKind, id: &str) -> CoreResult<TitleDetail> {
        let silent = *self.silent.lock().unwrap();
        if silent {
            std::future::pending::<()>().await;
        }
        self.check()?;
        let titles = self.titles.lock().unwrap();
        titles
            .get(id)
            .cloned()
            .ok_or_else(|| CoreError::NotFound("Title".into()))
    }
}

pub fn remote(id: &str, group: Option<&str>, cached: bool) -> ResolvedStream {
    ResolvedStream {
        info: StreamInfo {
            id: id.into(),
            origin: StreamOrigin::Remote,
            filename: Some(format!("{id}.mkv")),
            resolution: Some("1080p".into()),
            quality: None,
            encode: None,
            visual_tags: Vec::new(),
            audio_tags: Vec::new(),
            languages: Vec::new(),
            size_bytes: None,
            addon: Some("Addon".into()),
            service: None,
            cached: Some(cached),
            binge_group: group.map(Into::into),
        },
        location: StreamLocation::Remote {
            url: format!("http://upstream.test/{SECRET}/{id}")
                .parse()
                .unwrap(),
            headers: BTreeMap::from([("x-key".to_owned(), SECRET.to_owned())]),
        },
        subtitles: Vec::new(),
    }
}

pub struct FakeSources {
    pub configured: Mutex<bool>,
    pub fails: Mutex<bool>,
    pub checks: Mutex<u32>,
    pub streams: Mutex<Vec<ResolvedStream>>,
}

impl Default for FakeSources {
    fn default() -> Self {
        Self {
            configured: Mutex::new(true),
            fails: Mutex::new(false),
            checks: Mutex::new(0),
            streams: Mutex::new(vec![
                remote("r1", None, false),
                remote("r2", Some("g2"), true),
                remote("r3", Some("g3"), false),
                remote("r4", None, true),
            ]),
        }
    }
}

impl FakeSources {
    fn check_up(&self) -> CoreResult<()> {
        if *self.fails.lock().unwrap() {
            return Err(CoreError::Upstream("AIOStreams does not answer".into()));
        }
        Ok(())
    }
}

#[async_trait]
impl StreamSource for FakeSources {
    fn is_configured(&self) -> bool {
        *self.configured.lock().unwrap()
    }

    async fn streams(&self, _: MediaKind, _: &str) -> CoreResult<StreamList> {
        self.check_up()?;
        Ok(StreamList {
            streams: self.streams.lock().unwrap().clone(),
            errors: vec!["One addon failed".into()],
        })
    }

    async fn resolve(&self, stream_id: &str) -> CoreResult<ResolvedStream> {
        let streams = self.streams.lock().unwrap();
        streams
            .iter()
            .find(|s| s.info.id == stream_id)
            .cloned()
            .ok_or_else(|| CoreError::NotFound("Stream".into()))
    }

    async fn check(&self) -> CoreResult<String> {
        *self.checks.lock().unwrap() += 1;
        self.check_up()?;
        Ok("2.38.1".into())
    }
}

/// Plays files directly and remote sources as HLS.
#[derive(Default)]
pub struct FakePlayer {
    pub requests: Mutex<Vec<PlaybackRequest>>,
    /// Sources (last part of the address or path) that do not open.
    pub unplayable: Mutex<BTreeSet<String>>,
    /// Sources without the language they claim.
    pub foreign: Mutex<BTreeSet<String>>,
    /// Sources that never answer.
    pub silent: Mutex<BTreeSet<String>>,
    /// Sources the server has no capacity for.
    pub busy: Mutex<BTreeSet<String>>,
    pub content_type: Mutex<Option<String>>,
    sessions: Mutex<HashMap<Uuid, (String, SessionInfo)>>,
}

impl FakePlayer {
    pub fn opened(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|r| source_name(&r.input)).collect()
    }

    pub fn last(&self) -> PlaybackRequest {
        self.requests.lock().unwrap().last().unwrap().clone()
    }

    pub fn expire_all(&self) {
        self.sessions.lock().unwrap().clear();
    }

    fn body(&self, content_type: &str, status: u16, text: String) -> MediaBody {
        let forced = self.content_type.lock().unwrap().clone();
        MediaBody {
            status,
            content_type: forced.unwrap_or_else(|| content_type.into()),
            content_length: Some(text.len() as u64),
            content_range: (status == 206).then(|| "bytes 0-3/10".into()),
            accept_ranges: true,
            body: Box::pin(futures_util::stream::iter([Ok(text.into())])),
        }
    }
}

fn source_name(input: &PlaybackInput) -> String {
    match input {
        PlaybackInput::Remote { url, .. } => url.path().rsplit('/').next().unwrap().to_owned(),
        PlaybackInput::File(path) => path.file_name().unwrap().to_str().unwrap().to_owned(),
    }
}

#[async_trait]
impl Player for FakePlayer {
    async fn open(&self, request: PlaybackRequest) -> CoreResult<SessionInfo> {
        let name = source_name(&request.input);
        let mode = match request.input {
            PlaybackInput::File(_) => PlaybackMode::Direct,
            PlaybackInput::Remote { .. } => PlaybackMode::Remux,
        };
        let owner = request.owner.clone();
        let offset_secs = request.start_secs;
        let is_required = request.required_language.is_some();
        self.requests.lock().unwrap().push(request);
        let silent = self.silent.lock().unwrap().contains(&name);
        if silent {
            std::future::pending::<()>().await;
        }
        if self.busy.lock().unwrap().contains(&name) {
            return Err(CoreError::Unavailable(
                "Too many people are watching".into(),
            ));
        }
        if self.unplayable.lock().unwrap().contains(&name) {
            return Err(CoreError::Upstream("The source cannot be played".into()));
        }
        if is_required && self.foreign.lock().unwrap().contains(&name) {
            return Err(CoreError::NotFound("audio in the wanted language".into()));
        }
        let info = SessionInfo {
            id: Uuid::new_v4(),
            mode,
            duration_secs: Some(1000.0),
            offset_secs,
            video_codec: Some("h264".into()),
            width: None,
            height: None,
            hdr: false,
            audio_index: None,
            audio_tracks: Vec::new(),
            subtitles: Vec::new(),
            chapters: Vec::new(),
            created_at: Utc::now(),
        };
        let mut sessions = self.sessions.lock().unwrap();
        sessions.insert(info.id, (owner, info.clone()));
        Ok(info)
    }

    async fn canvas(&self, _: &PlaybackInput) -> CoreResult<Canvas> {
        Ok(Canvas::default())
    }

    async fn look(&self, _: &PlaybackInput) -> CoreResult<Look> {
        unimplemented!()
    }

    async fn frame(
        &self,
        input: &PlaybackInput,
        _: &Canvas,
        shot: Shot,
        shape: FrameShape,
    ) -> CoreResult<Frame> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF];
        bytes.extend(format!("{} {} {shape:?}", source_name(input), shot.at_secs).bytes());
        Ok(Frame {
            bytes,
            focus: Focus { x: 60, y: 20 },
        })
    }

    async fn info(&self, owner: &str, id: Uuid) -> CoreResult<SessionInfo> {
        let sessions = self.sessions.lock().unwrap();
        sessions
            .get(&id)
            .filter(|(o, _)| o == owner)
            .map(|(_, info)| info.clone())
            .ok_or_else(|| CoreError::NotFound("Playback session".into()))
    }

    async fn touch(&self, owner: &str, id: Uuid) -> CoreResult<()> {
        self.info(owner, id).await.map(|_| ())
    }

    async fn close(&self, owner: &str, id: Uuid) -> CoreResult<()> {
        self.info(owner, id).await?;
        self.sessions.lock().unwrap().remove(&id);
        Ok(())
    }

    async fn file(&self, owner: &str, id: Uuid, range: Option<&str>) -> CoreResult<MediaBody> {
        self.info(owner, id).await?;
        Ok(match range {
            Some(_) => self.body("video/mp4", 206, "0123".into()),
            None => self.body("video/mp4", 200, "0123456789".into()),
        })
    }

    async fn hls(&self, owner: &str, id: Uuid, name: &str) -> CoreResult<MediaBody> {
        self.info(owner, id).await?;
        Ok(match name {
            "index.m3u8" => self.body("application/vnd.apple.mpegurl", 200, "#EXTM3U".into()),
            _ => self.body("video/mp4", 200, "segment".into()),
        })
    }

    async fn subtitle(&self, owner: &str, id: Uuid, track: u32) -> CoreResult<String> {
        self.info(owner, id).await?;
        Ok(format!("WEBVTT\n\ntrack {track}"))
    }

    async fn probe(&self, _: &PlaybackInput) -> CoreResult<MediaFacts> {
        Ok(MediaFacts::default())
    }

    fn active_sessions(&self) -> usize {
        self.sessions.lock().unwrap().len()
    }
}

pub struct FakeLibrary {
    store: Arc<dyn Store>,
    pub configured: Mutex<bool>,
    pub running: Mutex<bool>,
}

#[async_trait]
impl Library for FakeLibrary {
    fn is_configured(&self) -> bool {
        *self.configured.lock().unwrap()
    }

    async fn start_scan(&self) -> CoreResult<()> {
        let mut running = self.running.lock().unwrap();
        if *running {
            return Err(CoreError::Conflict("A scan is already running".into()));
        }
        *running = true;
        Ok(())
    }

    async fn status(&self) -> ScanStatus {
        ScanStatus {
            running: *self.running.lock().unwrap(),
            ..ScanStatus::default()
        }
    }

    fn look_for_pictures(&self) {}

    async fn set_match(&self, file: Uuid, new: FileMatch) -> CoreResult<LibraryFile> {
        let mut file = self.store.library_file(file).await?;
        file.title_id = new.title_id;
        file.kind = new.kind;
        file.match_locked = true;
        self.store.upsert_library_file(&file).await?;
        Ok(file)
    }

    async fn resolve(&self, file: &LibraryFile) -> CoreResult<PlaybackInput> {
        Ok(PlaybackInput::File(
            PathBuf::from("/srv/media").join(&file.path),
        ))
    }
}

pub fn library_file(title: Option<&str>, kind: MediaKind, path: &str) -> LibraryFile {
    LibraryFile {
        id: Uuid::new_v4(),
        folder: "Media".into(),
        path: path.into(),
        size_bytes: 1000,
        modified_at: DateTime::UNIX_EPOCH,
        added_at: Utc::now(),
        duration_secs: Some(1000.0),
        resolution: Some("1080p".into()),
        video_codec: Some("h264".into()),
        audio_languages: vec!["de".into()],
        parsed_name: "Holiday Video".into(),
        parsed_year: None,
        kind,
        season: (kind == MediaKind::Series).then_some(1),
        episode: (kind == MediaKind::Series).then_some(1),
        title_id: title.map(Into::into),
        title_name: title.map(|_| "The Title".into()),
        title_poster: None,
        match_locked: false,
        missing_since: None,
    }
}

pub struct TestApp {
    router: axum::Router,
    pub document: Document,
    pub metadata: Arc<FakeMetadata>,
    pub sources: Arc<FakeSources>,
    pub player: Arc<FakePlayer>,
    pub library: Arc<FakeLibrary>,
    pub store: Arc<dyn Store>,
    pub pool: Pool,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub text: String,
    pub json: Value,
}

impl Reply {
    pub fn code(&self) -> &str {
        self.json["code"].as_str().unwrap_or_default()
    }

    #[track_caller]
    pub fn ok(self) -> Value {
        assert!(self.status.is_success(), "{}: {}", self.status, self.text);
        self.json
    }

    pub fn header(&self, name: header::HeaderName) -> &str {
        self.headers[name].to_str().unwrap()
    }
}

/// Who sends a request.
#[derive(Clone, Copy)]
pub enum As<'a> {
    Anonymous,
    User(&'a str, &'a [&'a str]),
    Token(&'a str),
}

pub const ANNA: As<'static> = As::User("anna", DEFAULT);
pub const BEN: As<'static> = As::User("ben", DEFAULT);

fn group_of(permission: &str) -> String {
    format!("grp-acheron-{permission}")
}

impl TestApp {
    pub async fn new() -> Self {
        let mut config = Config::default();
        config.auth.forward_auth.enabled = true;
        config.auth.forward_auth.trusted_proxies = vec!["10.0.0.0/8".parse().unwrap()];

        let groups = Arc::new(MemoryRbacStore::new());
        for key in CATALOG.all_keys() {
            let group = PermissionGroup {
                name: group_of(&key),
                description: None,
                permissions: BTreeSet::from([key]),
                builtin: false,
                auto_discovered: false,
                updated_at: Utc::now(),
            };
            groups.upsert_group(&group).await.unwrap();
        }
        let rbac = RbacService::new(
            groups,
            CATALOG,
            config.rbac.clone(),
            DEFAULT_ACCESS.iter().copied(),
            [],
        );
        rbac.ensure_defaults().await.unwrap();

        let store: Arc<dyn Store> = Arc::new(MemoryStore::new());
        let metadata = Arc::new(FakeMetadata::default());
        let sources = Arc::new(FakeSources::default());
        let player = Arc::new(FakePlayer::default());
        let library = Arc::new(FakeLibrary {
            store: Arc::clone(&store),
            configured: Mutex::new(true),
            running: Mutex::new(false),
        });
        let auth = kronos_auth::Auth::builder(config.auth.clone(), &config.server)
            .api_tokens(Arc::new(StoreTokenVerifier(Arc::clone(&store))))
            .permission_resolver(Arc::new(rbac.clone()))
            .build()
            .unwrap();
        let server = kronos_http::Server::new(config.server.clone());
        let pool = Pool::default();
        let state = AppState {
            config: Arc::new(config),
            metadata: metadata.clone(),
            sources: sources.clone(),
            player: player.clone(),
            library: library.clone(),
            store: Arc::clone(&store),
            rbac,
            sessions: Sessions::default(),
            source_check: SourceCheck::default(),
            pool: pool.clone(),
            canvases: Canvases::default(),
        };
        let router = server.app(auth.install(router(state)));
        let document = request(As::Anonymous, Method::GET, "/openapi.json", None);
        let document = router.clone().oneshot(document).await.unwrap();
        let document = to_bytes(document.into_body(), 1 << 20).await.unwrap();
        Self {
            router,
            document: Document::new(serde_json::from_slice(&document).unwrap()),
            metadata,
            sources,
            player,
            library,
            store,
            pool,
        }
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, 1 << 20).await.unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let headers = format!("{:?}", parts.headers);
        assert!(
            !text.contains(SECRET) && !headers.contains(SECRET),
            "upstream address in a response: {text}"
        );
        Reply {
            status: parts.status,
            headers: parts.headers,
            json: serde_json::from_str(&text).unwrap_or(Value::Null),
            text,
        }
    }

    pub async fn call(
        &self,
        who: As<'_>,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Reply {
        let reply = self
            .send(request(who, method.clone(), path, body.clone()))
            .await;
        if reply.status.is_success() {
            let answer = (reply.status, &reply.json);
            self.document.check(&method, path, body.as_ref(), answer);
        }
        reply
    }

    pub async fn get(&self, who: As<'_>, path: &str) -> Reply {
        self.call(who, Method::GET, path, None).await
    }

    pub async fn post(&self, who: As<'_>, path: &str, body: Value) -> Reply {
        self.call(who, Method::POST, path, Some(body)).await
    }

    pub async fn put(&self, who: As<'_>, path: &str, body: Value) -> Reply {
        self.call(who, Method::PUT, path, Some(body)).await
    }

    pub async fn delete(&self, who: As<'_>, path: &str) -> Reply {
        self.call(who, Method::DELETE, path, None).await
    }

    pub async fn add_file(&self, title: Option<&str>, kind: MediaKind, path: &str) -> LibraryFile {
        let file = library_file(title, kind, path);
        self.store.upsert_library_file(&file).await.unwrap();
        file
    }
}

pub fn request(who: As<'_>, method: Method, path: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(format!("/api/v1{path}"));
    match who {
        As::Anonymous => {}
        As::User(name, permissions) => {
            let groups: Vec<_> = permissions.iter().map(|p| group_of(p)).collect();
            builder = builder
                .header("x-authentik-uid", format!("uid-{name}"))
                .header("x-authentik-username", name)
                .header("x-authentik-groups", groups.join("|"));
        }
        As::Token(token) => {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
    }
    let mut request = match body {
        Some(json) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 5], 4000))));
    request
}
