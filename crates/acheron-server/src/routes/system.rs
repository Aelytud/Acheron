use acheron_core::access::SYSTEM_READ;
use acheron_core::media::ScanStatus;
use axum::extract::State;
use kronos_http::Json;
use serde::Serialize;

use crate::access::Viewer;
use crate::error::AppResult;
use crate::source_check::SourceStatus;
use crate::state::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts in the answer"
)]
pub struct Instance {
    name: &'static str,
    version: &'static str,
    sources_configured: bool,
    library_configured: bool,
    /// What the person sees: the catalog, and at least a part of the library.
    catalog: bool,
    library: bool,
}

pub async fn instance(viewer: Viewer, State(state): State<AppState>) -> Json<Instance> {
    Json(Instance {
        name: "Acheron",
        version: env!("CARGO_PKG_VERSION"),
        sources_configured: state.sources.is_configured(),
        library_configured: state.library.is_configured(),
        catalog: viewer.browses(),
        library: viewer.reads_library(),
    })
}

#[derive(Debug, Serialize)]
pub struct Status {
    aiostreams: SourceStatus,
    library: ScanStatus,
    playback: PlaybackStatus,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackStatus {
    active: usize,
    max_sessions: usize,
    max_transcodes: usize,
}

pub async fn status(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<Status>> {
    viewer.require(SYSTEM_READ)?;
    let (aiostreams, library) = tokio::join!(
        state.source_check.status(&*state.sources),
        state.library.status()
    );
    Ok(Json(Status {
        aiostreams,
        library,
        playback: PlaybackStatus {
            active: state.player.active_sessions(),
            max_sessions: state.config.playback.max_sessions,
            max_transcodes: state.config.playback.max_transcodes,
        },
    }))
}
