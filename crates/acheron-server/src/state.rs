use std::sync::Arc;

use acheron_core::Config;
use acheron_core::ports::{Library, Metadata, Player, Store, StreamSource};
use kronos_rbac::RbacService;

use crate::recommend::Pool;
use crate::sessions::Sessions;
use crate::source_check::SourceCheck;

/// Shared state of all handlers (cheap to clone).
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub metadata: Arc<dyn Metadata>,
    pub sources: Arc<dyn StreamSource>,
    pub player: Arc<dyn Player>,
    pub library: Arc<dyn Library>,
    pub store: Arc<dyn Store>,
    pub rbac: RbacService,
    /// What is being played in the open playback sessions.
    pub sessions: Sessions,
    pub source_check: SourceCheck,
    /// Titles that can be recommended.
    pub pool: Pool,
}
