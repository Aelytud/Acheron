//! What is played in the open playback sessions. The player knows files and codecs only.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use acheron_core::media::{Episode, MediaKind, TitleDetail};
use acheron_core::stream::StreamInfo;
use acheron_core::user::Progress;
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayingTitle {
    pub id: String,
    pub kind: MediaKind,
    pub name: String,
    pub episode_name: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub video_id: String,
    pub poster: Option<String>,
    pub background: Option<String>,
}

impl PlayingTitle {
    /// Playback works without title data; earlier progress and the source then name the title.
    pub fn new(
        kind: MediaKind,
        title_id: &str,
        video_id: &str,
        detail: Option<&TitleDetail>,
        progress: &[Progress],
        stream: &StreamInfo,
    ) -> Self {
        let summary = detail.map(|d| &d.summary);
        let episode = detail.and_then(|d| d.episodes.iter().find(|e| e.video_id == video_id));
        let earlier = progress
            .iter()
            .find(|p| p.video_id == video_id)
            .or_else(|| progress.first());
        let same_video = earlier.filter(|p| p.video_id == video_id);
        Self {
            id: title_id.to_owned(),
            kind,
            name: summary
                .map(|s| s.name.clone())
                .or_else(|| earlier.map(|p| p.name.clone()))
                .or_else(|| stream.filename.clone())
                .unwrap_or_else(|| title_id.to_owned()),
            episode_name: episode
                .map(|e| e.name.clone())
                .or_else(|| same_video.and_then(|p| p.episode_name.clone())),
            season: episode
                .map(|e| e.season)
                .or_else(|| same_video.and_then(|p| p.season)),
            episode: episode
                .map(|e| e.episode)
                .or_else(|| same_video.and_then(|p| p.episode)),
            video_id: video_id.to_owned(),
            poster: summary
                .and_then(|s| s.poster.clone())
                .or_else(|| earlier.and_then(|p| p.poster.clone())),
            background: summary
                .and_then(|s| s.background.clone())
                .or_else(|| earlier.and_then(|p| p.background.clone())),
        }
    }
}

#[derive(Debug)]
pub struct Playing {
    /// The account.
    pub owner: String,
    /// Whose place is saved, also if someone else is chosen meanwhile.
    pub person: String,
    pub title: PlayingTitle,
    pub stream: StreamInfo,
    pub next_episode: Option<Episode>,
    /// Second of the title at which playback begins.
    pub start_secs: f64,
    /// Length of the file; the browser only knows the part it has loaded.
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Sessions(Arc<Mutex<HashMap<Uuid, Arc<Playing>>>>);

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, HashMap<Uuid, Arc<Playing>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn insert(&self, id: Uuid, playing: Arc<Playing>) {
        self.lock().insert(id, playing);
    }

    pub fn get(&self, owner: &str, id: Uuid) -> Option<Arc<Playing>> {
        self.lock().get(&id).filter(|p| p.owner == owner).cloned()
    }

    pub fn remove(&self, owner: &str, id: Uuid) {
        let mut sessions = self.lock();
        if sessions.get(&id).is_some_and(|p| p.owner == owner) {
            sessions.remove(&id);
        }
    }

    pub fn all(&self) -> Vec<(Uuid, Arc<Playing>)> {
        self.lock()
            .iter()
            .map(|(id, playing)| (*id, Arc::clone(playing)))
            .collect()
    }
}
