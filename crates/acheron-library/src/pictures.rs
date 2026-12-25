//! Poster, background and scenes for titles no catalog knows, taken out of their videos.

use std::collections::{HashMap, HashSet};

use acheron_core::CoreResult;
use acheron_core::media::{
    FileScenes, ImageSlot, LibraryFile, PICTURE_REVISION, Scene, TitleExtra, TitleImage,
};
use acheron_core::playback::{FrameShape, Look, PlaybackInput};
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::service::Inner;
use crate::walk::FileSource;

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

/// What is missing for a file.
#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    file: LibraryFile,
    slots: Vec<ImageSlot>,
    scenes: bool,
}

/// Pictures are missing, or were taken by an older version. What a person chose stays.
fn open_slots(extra: Option<&TitleExtra>) -> Vec<ImageSlot> {
    ImageSlot::ALL
        .into_iter()
        .filter(|slot| {
            extra
                .and_then(|e| e.images.iter().find(|i| i.slot == *slot))
                .is_none_or(|i| i.automatic && i.revision < PICTURE_REVISION)
        })
        .collect()
}

fn wanted(
    files: Vec<LibraryFile>,
    extras: &[TitleExtra],
    searched: &HashMap<Uuid, DateTime<Utc>>,
) -> Vec<Wanted> {
    // The first file of a title stands for it: episode 1 rather than the last one added.
    let mut first: HashMap<String, &LibraryFile> = HashMap::new();
    let order = |f: &LibraryFile| (f.season, f.episode, f.path.clone());
    for file in files.iter().filter(|f| f.title_poster.is_none()) {
        first
            .entry(file.effective_title_id())
            .and_modify(|known| {
                if order(file) < order(known) {
                    *known = file;
                }
            })
            .or_insert(file);
    }
    let first: HashMap<Uuid, String> = first.into_iter().map(|(id, f)| (f.id, id)).collect();
    let mut wanted: Vec<_> = files
        .into_iter()
        .filter_map(|file| {
            let slots = first
                .get(&file.id)
                .map_or_default(|title| open_slots(extras.iter().find(|e| e.title_id == *title)));
            // The store keeps microseconds.
            let is_searched = searched
                .get(&file.id)
                .is_some_and(|at| at.timestamp_micros() == file.modified_at.timestamp_micros());
            let scenes = file.title_id.is_none() && !is_searched;
            (scenes || !slots.is_empty()).then_some(Wanted {
                file,
                slots,
                scenes,
            })
        })
        .collect();
    // What was added last is looked at first.
    wanted.sort_by_key(|w| std::cmp::Reverse(w.file.added_at));
    wanted
}

async fn fill_gaps(library: &Inner, failed: &mut HashSet<(Uuid, DateTime<Utc>)>) -> CoreResult<()> {
    let store = &library.store;
    let extras = store.title_extras().await?;
    let searched = store.files_with_scenes().await?.into_iter().collect();
    let mut taken = 0_usize;
    for wanted in wanted(store.library_files().await?, &extras, &searched) {
        let key = (wanted.file.id, wanted.file.modified_at);
        if failed.contains(&key) {
            continue;
        }
        if take(library, &wanted).await? {
            taken += 1;
        } else {
            failed.insert(key);
        }
    }
    if taken > 0 {
        tracing::info!(files = taken, "pictures taken out of videos");
    }
    Ok(())
}

async fn take(library: &Inner, wanted: &Wanted) -> CoreResult<bool> {
    let file = &wanted.file;
    let no_picture = |error| {
        tracing::debug!(%error, file = file.path, "no picture in the video");
        Ok(false)
    };
    let Ok(input) = library.input(&library.source(file)).await else {
        return Ok(false);
    };
    let look = match library.player.look(&input).await {
        Ok(look) => look,
        Err(error) => return no_picture(error),
    };
    let title = file.effective_title_id();
    for slot in &wanted.slots {
        let shot = match slot {
            ImageSlot::Poster => look.poster,
            ImageSlot::Background => look.background,
        };
        let frame = library
            .player
            .frame(&input, &look.canvas, shot, (*slot).into())
            .await;
        let frame = match frame {
            Ok(frame) => frame,
            Err(error) => return no_picture(error),
        };
        let image = TitleImage {
            content_type: "image/jpeg".into(),
            bytes: frame.bytes,
            automatic: true,
            focus: Some(frame.focus),
            revision: PICTURE_REVISION,
            updated_at: Utc::now(),
        };
        library
            .store
            .save_title_image(&title, *slot, &image)
            .await?;
    }
    if wanted.scenes {
        let (scenes, pictures) = scenes(library, &input, &look).await;
        let scenes = FileScenes {
            file_id: file.id,
            modified_at: file.modified_at,
            scenes,
        };
        library.store.save_scenes(&scenes, &pictures).await?;
    }
    Ok(true)
}

async fn scenes(library: &Inner, input: &PlaybackInput, look: &Look) -> (Vec<Scene>, Vec<Vec<u8>>) {
    let (mut scenes, mut pictures) = (Vec::new(), Vec::new());
    for (scene, shot) in &look.scenes {
        let shape = FrameShape::Scene;
        if let Ok(frame) = library
            .player
            .frame(input, &look.canvas, *shot, shape)
            .await
        {
            scenes.push(scene.clone());
            pictures.push(frame.bytes);
        }
    }
    (scenes, pictures)
}

impl Inner {
    fn source(&self, file: &LibraryFile) -> FileSource {
        match self.folders.iter().find(|f| f.name == file.folder) {
            Some(folder) => FileSource::Local(folder.path.join(&file.path)),
            None => FileSource::Seafile(file.path.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use acheron_core::media::ImageInfo;

    use super::*;

    fn image(slot: ImageSlot, automatic: bool, revision: i16) -> ImageInfo {
        ImageInfo {
            slot,
            automatic,
            focus: None,
            revision,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn only_old_automatic_pictures_are_taken_again() {
        let extra = |images| TitleExtra {
            images,
            ..TitleExtra::default()
        };
        let (poster, background) = (ImageSlot::Poster, ImageSlot::Background);
        assert_eq!(open_slots(None), [poster, background]);
        let mixed = extra(vec![image(poster, false, 1), image(background, true, 1)]);
        assert_eq!(open_slots(Some(&mixed)), [background]);
        let new = extra(vec![
            image(poster, true, PICTURE_REVISION),
            image(background, false, 1),
        ]);
        assert_eq!(open_slots(Some(&new)), []);
        assert_eq!(
            open_slots(Some(&extra(vec![image(poster, false, 1)]))),
            [background]
        );
    }
}
