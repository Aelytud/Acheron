//! Compares the folders with the stored files.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use acheron_core::media::{LibraryFile, MediaKind};
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::parser::{ParsedPath, parse};
use crate::walk::{FolderContent, FoundFile};

/// A file that is there, as it should be stored.
pub struct PlannedFile {
    pub file: LibraryFile,
    pub parsed: ParsedPath,
    /// The technical facts are missing or outdated: read them from here.
    pub probe: Option<PathBuf>,
    /// Differs from what is stored.
    pub is_changed: bool,
}

#[derive(Default)]
pub struct Plan {
    pub files: Vec<PlannedFile>,
    pub added: u64,
    /// Not found by this scan, but by the one before.
    pub newly_missing: Vec<Uuid>,
    /// Missing for so long that they can be deleted.
    pub expired: Vec<Uuid>,
    pub problems: Vec<String>,
}

type Fingerprint = (u64, DateTime<Utc>);

/// `stored` includes missing files. Those that are missing since `expired_before` are deleted.
pub fn plan(
    stored: Vec<LibraryFile>,
    mut folders: Vec<(String, FolderContent)>,
    expired_before: Option<DateTime<Utc>>,
) -> Plan {
    let mut plan = Plan::default();
    for (name, content) in &mut folders {
        plan.problems.append(&mut content.problems);
        // What an unmounted disk looks like.
        let is_empty = content.files.is_empty() && content.unsettled.is_empty();
        if content.is_complete && is_empty && stored.iter().any(|f| f.folder == *name) {
            content.is_complete = false;
            plan.problems.push(format!(
                "Folder \"{name}\" is empty but had files before. Check that it is mounted. Its files are kept in the library."
            ));
        }
    }
    let incomplete: HashSet<String> = folders
        .iter()
        .filter(|(_, c)| !c.is_complete)
        .map(|(name, _)| name.clone())
        .collect();

    let mut stored: HashMap<(String, String), LibraryFile> = stored
        .into_iter()
        .map(|f| ((f.folder.clone(), f.path.clone()), f))
        .collect();
    let mut left = Vec::new();
    let mut subfolders: HashSet<(String, String)> = HashSet::new();
    let mut broken_links: Vec<(String, String)> = Vec::new();
    for (folder, content) in folders {
        let present = content.files.iter().map(|f| &f.path);
        for path in present.chain(&content.unsettled) {
            subfolders.extend(parents(path).map(|p| (folder.clone(), p.to_owned())));
        }
        broken_links.extend(
            content
                .broken_links
                .into_iter()
                .map(|l| (folder.clone(), l)),
        );
        for path in content.unsettled {
            stored.remove(&(folder.clone(), path));
        }
        for found in content.files {
            let key = (folder.clone(), found.path.clone());
            let is_same = |f: &LibraryFile| fingerprint(f) == (found.size_bytes, found.modified_at);
            if stored.get(&key).is_some_and(is_same)
                && let Some(file) = stored.remove(&key)
            {
                let needs_probe = file.duration_secs.is_none() && file.video_codec.is_none();
                let probe = needs_probe.then_some(found.absolute);
                plan.files.push(planned(file, probe, false));
            } else {
                left.push((key, found));
            }
        }
    }

    // Moves come before replacements, so that renaming a row of episodes moves each of them.
    let mut movable: HashMap<Fingerprint, Vec<LibraryFile>> = HashMap::new();
    for file in stored
        .values()
        .filter(|f| f.missing_since.is_some() || !incomplete.contains(&f.folder))
    {
        movable
            .entry(fingerprint(file))
            .or_default()
            .push(file.clone());
    }
    let mut replaced_or_new = Vec::new();
    for (key, found) in left {
        let Some(mut file) = take_moved(&mut movable, &found) else {
            replaced_or_new.push((key, found));
            continue;
        };
        stored.remove(&(file.folder.clone(), file.path.clone()));
        (file.folder, file.path) = key;
        plan.files.push(planned(file, None, true));
    }
    for (key, found) in replaced_or_new {
        let file = if let Some(mut file) = stored.remove(&key) {
            file.size_bytes = found.size_bytes;
            file.modified_at = found.modified_at;
            file
        } else {
            plan.added += 1;
            new_file(key, &found)
        };
        plan.files.push(planned(file, Some(found.absolute), true));
    }

    // Files below the topmost subfolder in which nothing is left, by folder and subfolder.
    let mut vacated: BTreeMap<(String, String), u32> = BTreeMap::new();
    for file in stored.into_values() {
        if incomplete.contains(&file.folder) {
            continue;
        }
        let is_behind_link = broken_links.iter().any(|(folder, link)| {
            *folder == file.folder && (file.path == *link || parents(&file.path).any(|p| p == link))
        });
        match file.missing_since {
            Some(since) if !is_behind_link && expired_before.is_some_and(|t| since <= t) => {
                plan.expired.push(file.id);
                continue;
            }
            Some(_) => {}
            None => plan.newly_missing.push(file.id),
        }
        let vacant = parents(&file.path)
            .map(|p| (file.folder.clone(), p.to_owned()))
            .find(|key| !subfolders.contains(key));
        if let Some(key) = vacant.filter(|_| !is_behind_link) {
            *vacated.entry(key).or_default() += 1;
        }
    }
    plan.problems.extend(describe_vacated(&vacated));
    plan
}

/// Folders above a file, topmost first: "a" and "a/b" for "a/b/c.mkv".
fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(index, _)| &path[..index])
}

/// One message per folder.
fn describe_vacated(vacated: &BTreeMap<(String, String), u32>) -> Vec<String> {
    let mut by_folder: BTreeMap<&str, Vec<(&str, u32)>> = BTreeMap::new();
    for ((folder, subfolder), files) in vacated {
        by_folder
            .entry(folder)
            .or_default()
            .push((subfolder, *files));
    }
    by_folder
        .into_iter()
        .map(|(folder, subfolders)| {
            let files: u32 = subfolders.iter().map(|(_, files)| files).sum();
            let first = subfolders[0].0;
            let others = match subfolders.len() - 1 {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            format!(
                "Subfolder \"{first}\"{others} in folder \"{folder}\" had media before and is now empty or gone. If you did not delete it, check that it is mounted. Missing files: {files}. They are hidden for now and come back when they are found again."
            )
        })
        .collect()
}

fn fingerprint(file: &LibraryFile) -> Fingerprint {
    (file.size_bytes, file.modified_at)
}

/// The vanished file with the same size and time. With several of them only the same file name
/// tells which one it is.
fn take_moved(
    movable: &mut HashMap<Fingerprint, Vec<LibraryFile>>,
    found: &FoundFile,
) -> Option<LibraryFile> {
    let files = movable.get_mut(&(found.size_bytes, found.modified_at))?;
    let name = |path: &str| path.rsplit('/').next().map(ToOwned::to_owned);
    let index = files
        .iter()
        .position(|f| name(&f.path) == name(&found.path))
        .or_else(|| (files.len() == 1).then_some(0))?;
    Some(files.swap_remove(index))
}

fn new_file((folder, path): (String, String), found: &FoundFile) -> LibraryFile {
    LibraryFile {
        id: Uuid::new_v4(),
        folder,
        path,
        size_bytes: found.size_bytes,
        modified_at: found.modified_at,
        added_at: Utc::now(),
        duration_secs: None,
        resolution: None,
        video_codec: None,
        audio_languages: Vec::new(),
        parsed_name: String::new(),
        parsed_year: None,
        kind: MediaKind::Movie,
        season: None,
        episode: None,
        title_id: None,
        title_name: None,
        title_poster: None,
        match_locked: false,
        missing_since: None,
    }
}

/// Takes over what the path says, except where a match already decided.
pub fn planned(mut file: LibraryFile, probe: Option<PathBuf>, is_changed: bool) -> PlannedFile {
    let parsed = parse(&file.path);
    let before = file.clone();
    let best = &parsed.candidates[0];
    file.parsed_name.clone_from(&best.name);
    file.parsed_year = best.year;
    file.missing_since = None;
    if file.title_id.is_none() && !file.match_locked {
        file.kind = parsed.kind;
        file.season = parsed.season;
        file.episode = parsed.episode;
    }
    PlannedFile {
        is_changed: is_changed || file != before,
        file,
        parsed,
        probe,
    }
}
