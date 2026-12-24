//! Poster and background for titles no catalog knows, taken out of their videos.

use std::collections::{HashMap, HashSet};

use acheron_core::CoreResult;
use acheron_core::media::{ImageSlot, LibraryFile, TitleImage};
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::service::Inner;
use crate::walk::FileSource;

/// Past logos and opening credits, before anything is given away.
const PLACE: f64 = 0.14;
const LATEST_SECS: f64 = 900.0;
/// For files whose length is not known.
const FALLBACK_SECS: f64 = 60.0;

/// Works whenever a scan is done, one file after the other: the pictures are not urgent, and the
/// disk is shared with people who are watching.
pub async fn take_pictures(library: &Inner) {
    // Files without a usable picture are only tried again when they change.
    let mut failed: HashSet<(Uuid, DateTime<Utc>)> = HashSet::new();
    loop {
        library.pictures.notified().await;
        if let Err(error) = fill_gaps(library, &mut failed).await {
            tracing::warn!(%error, "pictures for the library failed");
        }
    }
}

async fn fill_gaps(library: &Inner, failed: &mut HashSet<(Uuid, DateTime<Utc>)>) -> CoreResult<()> {
    let existing: HashSet<String> = library
        .store
        .title_extras()
        .await?
        .into_iter()
        .filter(|extra| extra.images.len() == ImageSlot::ALL.len())
        .map(|extra| extra.title_id)
        .collect();
    // The first file of a title stands for it: episode 1 rather than the last one added.
    let mut titles: HashMap<String, LibraryFile> = HashMap::new();
    for file in library.store.library_files().await? {
        if file.title_poster.is_some() || failed.contains(&(file.id, file.modified_at)) {
            continue;
        }
        let order = |f: &LibraryFile| (f.season, f.episode, f.path.clone());
        let id = file.effective_title_id();
        if !existing.contains(&id)
            && titles
                .get(&id)
                .is_none_or(|known| order(&file) < order(known))
        {
            titles.insert(id, file);
        }
    }
    let mut taken = 0_usize;
    for (id, file) in titles {
        if take(library, &id, &file).await? {
            taken += 1;
        } else {
            failed.insert((file.id, file.modified_at));
        }
    }
    if taken > 0 {
        tracing::info!(titles = taken, "pictures taken out of videos");
    }
    Ok(())
}

async fn take(library: &Inner, title: &str, file: &LibraryFile) -> CoreResult<bool> {
    let source = library.source(file);
    let Ok(input) = library.input(&source).await else {
        return Ok(false);
    };
    let at = file
        .duration_secs
        .map_or(FALLBACK_SECS, |length| (length * PLACE).min(LATEST_SECS));
    for slot in ImageSlot::ALL {
        match library.player.frame(&input, at, slot).await {
            Ok(bytes) => {
                let image = TitleImage {
                    content_type: "image/jpeg".into(),
                    bytes,
                    automatic: true,
                    updated_at: Utc::now(),
                };
                library.store.save_title_image(title, slot, &image).await?;
            }
            Err(error) => {
                tracing::debug!(%error, file = file.path, "no picture in the video");
                return Ok(false);
            }
        }
    }
    Ok(true)
}

impl Inner {
    fn source(&self, file: &LibraryFile) -> FileSource {
        match self.folders.iter().find(|f| f.name == file.folder) {
            Some(folder) => FileSource::Local(folder.path.join(&file.path)),
            None => FileSource::Seafile(file.path.clone()),
        }
    }
}
