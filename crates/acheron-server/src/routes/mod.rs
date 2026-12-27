//! The endpoints. One table describes them for the router and for the `OpenAPI` document, so
//! neither can miss one the other has.

mod catalogs;
mod extras;
mod history;
mod home;
mod imports;
mod library;
mod opening;
mod people;
mod playback;
mod preferences;
mod system;
mod tiers;
mod titles;
mod tokens;
mod watchlist;

use acheron_core::access::{LIBRARY_MANAGE, LIBRARY_READ, RBAC_MANAGE, RBAC_READ, SYSTEM_READ};
use axum::Router;
use axum::handler::Handler;
use axum::http::{Method, StatusCode};
use axum::routing::{MethodRouter, delete, get, post, put};
use kronos_http::Json;
use serde::Serialize;

use crate::openapi;
use crate::state::AppState;

/// List response of the platform.
#[derive(Debug, Serialize)]
struct Items<T> {
    items: Vec<T>,
}

/// An endpoint with its description; types in the notation of [`openapi`].
pub struct Endpoint {
    pub method: Method,
    /// Below `/api/v1`.
    pub path: &'static str,
    pub summary: &'static str,
    /// Needed besides `media.watch`. The handler checks it. For `library.read` a folder shared with
    /// a group of the person is enough, which also stands in for `media.watch`.
    pub permission: Option<&'static str>,
    pub query: &'static str,
    pub body: &'static str,
    pub status: StatusCode,
    /// Type or media type of the answer, empty for none.
    pub result: &'static str,
    handler: MethodRouter<AppState>,
}

impl Endpoint {
    fn new(
        method: Method,
        path: &'static str,
        summary: &'static str,
        handler: MethodRouter<AppState>,
    ) -> Self {
        Self {
            method,
            path,
            summary,
            permission: None,
            query: "",
            body: "",
            status: StatusCode::NO_CONTENT,
            result: "",
            handler,
        }
    }

    fn get<H: Handler<T, AppState>, T: 'static>(
        path: &'static str,
        summary: &'static str,
        handler: H,
    ) -> Self {
        Self::new(Method::GET, path, summary, get(handler))
    }

    fn post<H: Handler<T, AppState>, T: 'static>(
        path: &'static str,
        summary: &'static str,
        handler: H,
    ) -> Self {
        Self::new(Method::POST, path, summary, post(handler))
    }

    fn put<H: Handler<T, AppState>, T: 'static>(
        path: &'static str,
        summary: &'static str,
        handler: H,
    ) -> Self {
        Self::new(Method::PUT, path, summary, put(handler))
    }

    fn delete<H: Handler<T, AppState>, T: 'static>(
        path: &'static str,
        summary: &'static str,
        handler: H,
    ) -> Self {
        Self::new(Method::DELETE, path, summary, delete(handler))
    }

    fn needs(mut self, permission: &'static str) -> Self {
        self.permission = Some(permission);
        self
    }

    fn query(mut self, fields: &'static str) -> Self {
        self.query = fields;
        self
    }

    fn body(mut self, body: &'static str) -> Self {
        self.body = body;
        self
    }

    fn returns(mut self, result: &'static str) -> Self {
        self.status = StatusCode::OK;
        self.result = result;
        self
    }

    fn status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self
    }

    pub fn full_path(&self) -> String {
        format!("/api/v1{}", self.path)
    }
}

pub fn endpoints() -> Vec<Endpoint> {
    vec![
        Endpoint::get(
            "/instance",
            "Name and abilities of the server",
            system::instance,
        )
        .returns("Instance"),
        Endpoint::get(
            "/status",
            "State of sources, library and playback",
            system::status,
        )
        .needs(SYSTEM_READ)
        .returns("Status"),
        Endpoint::get("/people", "The people behind the account", people::list).returns("People"),
        Endpoint::post("/people", "Add a person", people::add)
            .body("EditPerson")
            .returns("Person")
            .status(StatusCode::CREATED),
        Endpoint::put("/people/{id}", "Change a person", people::edit)
            .body("EditPerson")
            .returns("Person"),
        Endpoint::delete(
            "/people/{id}",
            "Remove a person with everything they watched and saved",
            people::remove,
        ),
        Endpoint::get(
            "/seen",
            "Every title of which something was played",
            tiers::seen,
        )
        .returns("{items: SeenTitle[]}"),
        Endpoint::get("/tiers", "Tier list of the person", tiers::get).returns("Tiers"),
        Endpoint::put("/tiers", "Replace the tier list", tiers::save).body("SaveTiers"),
        Endpoint::put("/tiers/share", "Make a link to the tier list", tiers::share)
            .returns("Tiers"),
        Endpoint::delete(
            "/tiers/share",
            "End the sharing, the link is dead",
            tiers::unshare,
        ),
        Endpoint::get(
            "/shared-tiers/{id}",
            "Tier list that someone shared by link",
            tiers::shared,
        )
        .returns("SharedTiers"),
        Endpoint::get("/home", "Home page", home::home).returns("Home"),
        Endpoint::get(
            "/home/rows/{id}",
            "One recommended row, longer than on the home page",
            home::row,
        )
        .returns("HomeRow"),
        Endpoint::delete(
            "/home/continue/{titleId}",
            "Take a title out of Continue watching until it is watched again",
            home::hide,
        ),
        Endpoint::get("/catalogs", "Catalogs of the addons", catalogs::list)
            .returns("{items: CatalogInfo[]}"),
        Endpoint::get("/catalogs/{id}", "One page of a catalog", catalogs::page)
            .query("genre?: string, skip?: int")
            .returns("CatalogPage"),
        Endpoint::get(
            "/search",
            "Search titles, those of the library first",
            catalogs::search,
        )
        .query("q: string")
        .returns("{items: TitleSummary[]}"),
        Endpoint::get(
            "/titles/{kind}/{id}",
            "Title with your progress",
            titles::detail,
        )
        .returns("TitlePage"),
        Endpoint::get(
            "/titles/{kind}/{id}/related",
            "Rows to go on with: similar titles, the same people, the library",
            titles::related,
        )
        .returns("{rows: HomeRow[]}"),
        Endpoint::get(
            "/titles/{kind}/{id}/streams",
            "Sources of a video, files of the library first",
            titles::streams,
        )
        .query("videoId: string")
        .returns("{items: StreamInfo[], errors: string[]}"),
        Endpoint::put(
            "/titles/{kind}/{id}/watched",
            "Mark videos as watched, or remove their progress",
            titles::set_watched,
        )
        .body("Watched"),
        Endpoint::put(
            "/titles/{kind}/{id}/import",
            "Take over progress from another app; what is newer here stays",
            imports::title,
        )
        .body("ImportTitle")
        .returns("Imported"),
        Endpoint::put(
            "/titles/{kind}/{id}/opinion",
            "Say whether you like a title, for the recommendations",
            titles::set_opinion,
        )
        .body("Opinion"),
        Endpoint::get(
            "/titles/{kind}/{id}/images/{slot}",
            "Picture of a library title, taken from the video or uploaded",
            extras::image,
        )
        .needs(LIBRARY_READ)
        .returns("image/*"),
        Endpoint::post("/playback", "Open a playback session", playback::open)
            .body("OpenPlayback")
            .returns("PlaybackSession")
            .status(StatusCode::CREATED),
        Endpoint::get("/playback/{id}", "Playback session", playback::session)
            .returns("PlaybackSession"),
        Endpoint::delete("/playback/{id}", "End a playback session", playback::close),
        Endpoint::post(
            "/playback/{id}/progress",
            "Report the position and keep the session open",
            playback::progress,
        )
        .body("ProgressReport"),
        Endpoint::get(
            "/playback/{id}/file",
            "Media of a direct session, with range requests",
            playback::file,
        )
        .returns("video/*"),
        Endpoint::get(
            "/playback/{id}/hls/{name}",
            "Playlist (index.m3u8) and segments of an HLS session",
            playback::hls,
        )
        .returns("application/vnd.apple.mpegurl"),
        Endpoint::get(
            "/playback/{id}/subtitles/{track}",
            "Subtitles as WebVTT",
            playback::subtitle,
        )
        .returns("text/vtt"),
        Endpoint::get("/watchlist", "Your watchlist", watchlist::list)
            .returns("{items: WatchlistEntry[]}"),
        Endpoint::put("/watchlist/{kind}/{id}", "Add a title", watchlist::add)
            .returns("WatchlistEntry"),
        Endpoint::delete(
            "/watchlist/{kind}/{id}",
            "Remove a title",
            watchlist::remove,
        ),
        Endpoint::get("/history", "What you watched, newest first", history::list)
            .query("limit?: int, cursor?: string")
            .returns("{items: Progress[], nextCursor: string?}"),
        Endpoint::delete(
            "/history/{titleId}",
            "Remove a title or one video from the history",
            history::remove,
        )
        .query("videoId?: string"),
        Endpoint::get("/preferences", "Your preferences", preferences::get)
            .returns("OwnPreferences"),
        Endpoint::put("/preferences", "Save your preferences", preferences::save)
            .body("Preferences")
            .returns("OwnPreferences"),
        Endpoint::get("/library/files", "Files of the library", library::files)
            .needs(LIBRARY_READ)
            .query("state?: FileState")
            .returns("{items: LibraryFile[]}"),
        Endpoint::get(
            "/library/folders",
            "Folders of the library and the groups they are shared with",
            library::folders,
        )
        .needs(RBAC_READ)
        .returns("{items: SharedFolder[]}"),
        Endpoint::put(
            "/library/folders",
            "Share a folder with groups; its videos are then all they see without other rights",
            library::share_folder,
        )
        .needs(RBAC_MANAGE)
        .body("ShareFolder"),
        Endpoint::put(
            "/library/files/{id}/match",
            "Correct which title a file belongs to",
            library::set_match,
        )
        .needs(LIBRARY_MANAGE)
        .body("FileMatch")
        .returns("LibraryFile"),
        Endpoint::get(
            "/library/files/{id}/frame",
            "Picture at a time of the video, as a preview",
            extras::frame,
        )
        .needs(LIBRARY_MANAGE)
        .query("at: number, slot: ImageSlot")
        .returns("image/jpeg"),
        Endpoint::get(
            "/library/files/{id}/scenes/{place}",
            "Picture of a scene of a library file",
            extras::scene,
        )
        .needs(LIBRARY_READ)
        .returns("image/jpeg"),
        Endpoint::get(
            "/library/titles/{kind}/{id}",
            "What was added to a library title, and what it was before",
            extras::title,
        )
        .needs(LIBRARY_MANAGE)
        .returns("LibraryTitle"),
        Endpoint::put(
            "/library/titles/{kind}/{id}",
            "Change name, texts and people of a library title; empty fields keep the original",
            extras::save,
        )
        .needs(LIBRARY_MANAGE)
        .body("TitleEdit"),
        Endpoint::put(
            "/library/titles/{kind}/{id}/images/{slot}",
            "Upload a picture (JPEG, PNG or WebP)",
            extras::upload,
        )
        .needs(LIBRARY_MANAGE)
        .body("image/*"),
        Endpoint::post(
            "/library/titles/{kind}/{id}/images/{slot}/frame",
            "Use a picture out of the video",
            extras::take,
        )
        .needs(LIBRARY_MANAGE)
        .body("TakeFrame"),
        Endpoint::delete(
            "/library/titles/{kind}/{id}/images/{slot}",
            "Go back to the picture of the catalog or an automatic one",
            extras::reset,
        )
        .needs(LIBRARY_MANAGE),
        Endpoint::get(
            "/library/scan",
            "State of the last scan",
            library::scan_status,
        )
        .needs(LIBRARY_READ)
        .returns("ScanStatus"),
        Endpoint::post("/library/scan", "Start a scan", library::start_scan)
            .needs(LIBRARY_MANAGE)
            .status(StatusCode::ACCEPTED),
        Endpoint::get("/tokens", "Your API tokens", tokens::list)
            .returns("{tokens: ApiTokenRecord[]}"),
        Endpoint::post(
            "/tokens",
            "Create an API token, shown only in this answer",
            tokens::create,
        )
        .body("CreateToken")
        .returns("{token: string, record: ApiTokenRecord}")
        .status(StatusCode::CREATED),
        Endpoint::delete("/tokens/{id}", "Revoke an API token", tokens::remove),
    ]
}

/// Builds the API router (wrap it with `Auth::install` and serve it with `kronos_http::Server`).
pub fn router(state: AppState) -> Router {
    let rbac = state.rbac.clone();
    let endpoints = endpoints();
    let document = openapi::document(&endpoints);
    endpoints
        .into_iter()
        .fold(Router::new(), |router, endpoint| {
            router.route(&endpoint.full_path(), endpoint.handler)
        })
        .with_state(state)
        // Public like in the other apps: it describes the API and holds no data.
        .route(
            "/api/v1/openapi.json",
            get(move || {
                let document = document.clone();
                async move { Json(document) }
            }),
        )
        .merge(kronos_rbac::router(rbac))
}
