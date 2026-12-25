use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use acheron_core::Config;
use acheron_core::playback::Canvas;
use acheron_core::ports::{Library, Metadata, Player, Store, StreamSource};
use chrono::{DateTime, Utc};
use kronos_rbac::RbacService;
use uuid::Uuid;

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
    pub canvases: Canvases,
}

type FileVersion = (Uuid, DateTime<Utc>);

/// Black bars of the files whose pictures someone is choosing from: looking for them takes several
/// seconds, and every move of the slider needs them.
#[derive(Clone, Default)]
pub struct Canvases(Arc<Mutex<HashMap<FileVersion, Canvas>>>);

impl Canvases {
    const MAX: usize = 200;

    pub fn get(&self, file: &FileVersion) -> Option<Canvas> {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.get(file).cloned()
    }

    pub fn keep(&self, file: FileVersion, canvas: Canvas) -> Canvas {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if known.len() >= Self::MAX {
            known.clear();
        }
        known.insert(file, canvas.clone());
        canvas
    }
}
