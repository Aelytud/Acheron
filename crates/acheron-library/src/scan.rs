//! One run over all folders.

use std::time::Duration;

use acheron_core::playback::MediaFacts;
use acheron_core::{CoreError, CoreResult};
use anyhow::Context as _;
use chrono::{DateTime, Utc};
use futures_util::{StreamExt as _, TryStreamExt as _, stream};

use crate::matching::find_matches;
use crate::plan::{PlannedFile, plan};
use crate::service::Inner;
use crate::walk::{FileSource, FolderContent, walk};

const PARALLEL_PROBES: usize = 4;
/// A hanging network drive must not stop the scan.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Returns whether files were left out because they may still be written. Files that are missing
/// since `expired_before` are deleted.
pub async fn scan(library: &Inner, expired_before: Option<DateTime<Utc>>) -> CoreResult<bool> {
    let folders = library.folders.clone();
    let cancelled = library.cancelled.subscribe();
    let mut contents: Vec<(String, FolderContent)> = tokio::task::spawn_blocking(move || {
        folders
            .iter()
            .map(|f| (f.name.clone(), walk(f, || *cancelled.borrow())))
            .collect()
    })
    .await
    .context("walking the folders failed")?;
    if let Some(seafile) = &library.seafile {
        contents.push((seafile.name.clone(), seafile.list().await));
    }

    let has_unsettled = contents.iter().any(|(_, c)| !c.unsettled.is_empty());

    let stored = library.store.library_files_with_missing().await?;
    let plan = plan(stored, contents, expired_before);
    library.update_status(|s| {
        s.errors.extend(plan.problems);
        s.files_total = Some(u64::try_from(plan.files.len()).unwrap_or(u64::MAX));
        s.added = plan.added;
        s.removed = u64::try_from(plan.newly_missing.len()).unwrap_or(u64::MAX);
    });
    library
        .store
        .mark_library_files_missing(&plan.newly_missing, Utc::now())
        .await?;
    library.store.remove_library_files(&plan.expired).await?;

    // Collected first: the compiler cannot prove a stream of borrowing closures `Send`.
    let jobs: Vec<_> = plan.files.iter().map(|f| save_facts(library, f)).collect();
    let unreadable: Vec<Option<String>> = stream::iter(jobs)
        .buffer_unordered(PARALLEL_PROBES)
        .try_collect()
        .await?;
    let unreadable: Vec<String> = unreadable.into_iter().flatten().collect();
    if let Some(first) = unreadable.first() {
        library.update_status(|s| {
            s.errors.push(format!(
                "{} files could not be analysed, for example \"{first}\". They may be damaged.",
                unreadable.len()
            ));
        });
    }

    let matches = find_matches(library.metadata.as_ref(), &plan.files).await;
    for file in &matches.files {
        library.save_match(file).await?;
    }
    if let Some(problem) = matches.problem {
        library.update_status(|s| {
            s.errors.push(format!(
                "Some titles could not be looked up and are tried again with the next scan: {problem}"
            ));
        });
    }
    Ok(has_unsettled)
}

/// Stores a file if something changed. Returns its path if it could not be analysed.
async fn save_facts(library: &Inner, planned: &PlannedFile) -> CoreResult<Option<String>> {
    let mut file = planned.file.clone();
    let mut unreadable = None;
    if let Some(source) = &planned.probe {
        let facts = probe(library, source).await;
        if facts.is_none() {
            unreadable = Some(format!("{}/{}", file.folder, file.path));
        }
        let facts = facts.unwrap_or_default();
        file.resolution = resolution(&facts).or_else(|| planned.parsed.resolution.clone());
        file.duration_secs = facts.duration_secs;
        file.video_codec = facts.video_codec;
        file.audio_languages = facts.audio_languages;
    }
    if planned.is_changed || (planned.probe.is_some() && unreadable.is_none()) {
        library.save_scanned(file).await?;
    }
    library.update_status(|s| s.files_seen += 1);
    Ok(unreadable)
}

async fn probe(library: &Inner, source: &FileSource) -> Option<MediaFacts> {
    let input = library.input(source).await.ok()?;
    match tokio::time::timeout(PROBE_TIMEOUT, library.player.probe(&input)).await {
        Ok(Ok(facts)) => Some(facts),
        Ok(Err(error)) => {
            tracing::debug!(%error, "file could not be analysed");
            None
        }
        Err(_) => None,
    }
}

/// By width as well: wide pictures have fewer lines than their name says.
fn resolution(facts: &MediaFacts) -> Option<String> {
    let (width, height) = (facts.width?, facts.height?);
    let name = if width >= 3200 || height >= 1800 {
        "2160p"
    } else if width >= 2300 || height >= 1300 {
        "1440p"
    } else if width >= 1700 || height >= 900 {
        "1080p"
    } else if width >= 1100 || height >= 650 {
        "720p"
    } else if height >= 540 {
        "576p"
    } else {
        "480p"
    };
    Some(name.to_owned())
}

/// Text for the status page.
pub fn describe(error: &CoreError) -> String {
    if let CoreError::Internal(error) = error {
        tracing::error!(error = format!("{error:#}"), "library scan failed");
        "The scan failed, see the server log".to_owned()
    } else {
        format!("The scan failed: {error}")
    }
}
