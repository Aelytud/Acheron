//! Finds the media files of a folder.

use std::cell::Cell;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use acheron_core::config::LibraryFolder;
use chrono::{DateTime, SubsecRound as _, Utc};
use regex::Regex;
use walkdir::WalkDir;

/// Files changed more recently may still be written.
const SETTLE_TIME: Duration = Duration::from_secs(60);
const MAX_SAMPLE_BYTES: u64 = 300_000_000;

const VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "m2ts", "mts", "mpg", "mpeg", "wmv", "flv",
    "ogv", "3gp", "divx",
];

const SKIPPED_FOLDERS: &[&str] = &[
    "sample",
    "samples",
    "trailer",
    "trailers",
    "featurettes",
    "behind the scenes",
    "deleted scenes",
    "@eadir",
    "#recycle",
    "@recycle",
    "$recycle.bin",
    "system volume information",
    "lost+found",
    "bdmv",
    "video_ts",
];

/// Only next to a title; at the top level it may be a title itself ("Extras" is a series).
const SKIPPED_SUBFOLDERS: &[&str] = &["extras", "extra", "bonus", "interviews", "scenes"];

/// Folders in which `SABnzbd` still unpacks or failed to.
const UNFINISHED_PREFIXES: &[&str] = &["_unpack_", "_failed_"];

static SAMPLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^sample(?:[-._ ]|$)|[-._ ]sample$").expect("valid pattern"));
/// Suffixes of Plex and Jellyfin for extras next to the movie.
static EXTRA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^trailer$|[-._ ]trailer\d*$|-(?:behindthescenes|deleted|deletedscene|featurette|interview|scene|short|clip|extra|other)$",
    )
    .expect("valid pattern")
});

/// Where the content of a file is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSource {
    Local(PathBuf),
    /// Path inside of the Seafile library.
    Seafile(String),
}

#[derive(Debug)]
pub struct FoundFile {
    /// Relative to the folder, separated by `/`.
    pub path: String,
    pub source: FileSource,
    pub size_bytes: u64,
    /// In the precision of the database.
    pub modified_at: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct FolderContent {
    pub files: Vec<FoundFile>,
    /// Paths of files that are there but may still be written.
    pub unsettled: HashSet<String>,
    /// Links whose target is away, like the disk it is on.
    pub broken_links: Vec<String>,
    /// Everything was readable, so a file that is not listed is gone.
    pub is_complete: bool,
    pub problems: Vec<String>,
}

pub fn walk(folder: &LibraryFolder, is_cancelled: impl Fn() -> bool) -> FolderContent {
    let mut content = FolderContent::default();
    let root = match folder.path.canonicalize() {
        Ok(root) if root.is_dir() => root,
        _ => {
            content.problems.push(format!(
                "Folder \"{}\" is not available. Check that it is mounted. Its files are kept in the library.",
                folder.name
            ));
            return content;
        }
    };

    let outside_links = Cell::new(0_u32);
    let mut unreadable = 0_u32;
    let mut unusable_names = 0_u32;
    let entries = WalkDir::new(&root)
        .follow_links(true)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name().to_string_lossy();
            if is_skipped(&name, entry.file_type().is_dir(), entry.depth()) {
                return false;
            }
            // Links to folders that hold such links again would multiply without end.
            let is_nested = entry.path_is_symlink()
                && entry.file_type().is_dir()
                && entry
                    .path()
                    .parent()
                    .is_none_or(|p| !p.canonicalize().is_ok_and(|real| real == p));
            if is_nested {
                return false;
            }
            // Playback refuses files outside the folder.
            let is_outside = entry.path_is_symlink()
                && !entry
                    .path()
                    .canonicalize()
                    .is_ok_and(|target| target.starts_with(&root));
            if is_outside {
                outside_links.set(outside_links.get() + 1);
            }
            !is_outside
        });
    for entry in entries {
        if is_cancelled() {
            return FolderContent::default();
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                if let Some(link) = broken_link(&root, &error) {
                    content.broken_links.push(link);
                } else {
                    unreadable += u32::from(is_read_error(&error));
                }
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                unreadable += u32::from(is_read_error(&error));
                continue;
            }
        };
        let size_bytes = metadata.len();
        if size_bytes == 0 || is_sample(entry.path(), size_bytes) {
            continue;
        }
        let Some(path) = relative(&root, entry.path()) else {
            unusable_names += 1;
            continue;
        };
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if is_unsettled(modified) {
            content.unsettled.insert(path);
            continue;
        }
        content.files.push(FoundFile {
            path,
            source: FileSource::Local(entry.into_path()),
            size_bytes,
            modified_at: DateTime::<Utc>::from(modified).trunc_subsecs(6),
        });
    }

    let name = &folder.name;
    if unreadable > 0 {
        content.problems.push(format!(
            "Parts of folder \"{name}\" could not be read. Check the permissions. Missing files are kept in the library."
        ));
    }
    if let Some(link) = content.broken_links.first() {
        content.problems.push(format!(
            "Folder \"{name}\" contains {} links without a target, for example \"{link}\". Check that the disk behind it is mounted.",
            content.broken_links.len()
        ));
    }
    if outside_links.get() > 0 {
        content.problems.push(format!(
            "Folder \"{name}\" contains {} links that point outside of it. They are skipped.",
            outside_links.get()
        ));
    }
    if unusable_names > 0 {
        content.problems.push(format!(
            "Folder \"{name}\" contains {unusable_names} files whose names are not valid UTF-8. They are skipped."
        ));
    }
    drop_extras(&mut content.files, &content.unsettled);
    content.is_complete = unreadable == 0;
    content
}

/// A file that vanished meanwhile and a link to a parent folder are no reason for concern.
fn is_read_error(error: &walkdir::Error) -> bool {
    error.loop_ancestor().is_none()
        && error
            .io_error()
            .is_none_or(|e| e.kind() != ErrorKind::NotFound)
}

/// Path of a link that leads nowhere, unlike a file that vanished during the scan.
fn broken_link(root: &Path, error: &walkdir::Error) -> Option<String> {
    let path = error.path()?;
    let is_broken = error.io_error()?.kind() == ErrorKind::NotFound && path.is_symlink();
    let is_hidden = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    (is_broken && !is_hidden).then(|| relative(root, path))?
}

fn is_unsettled(modified: SystemTime) -> bool {
    match SystemTime::now().duration_since(modified) {
        Ok(age) => age < SETTLE_TIME,
        // Slightly in the future: the clock of the NAS. Far in the future: a wrong date.
        Err(error) => error.duration() < SETTLE_TIME,
    }
}

/// `depth` is 1 for what lies directly in the folder.
pub fn is_skipped(name: &str, is_folder: bool, depth: usize) -> bool {
    let name = name.to_lowercase();
    if name.starts_with('.') {
        return true;
    }
    if is_folder {
        return SKIPPED_FOLDERS.contains(&name.as_str())
            || (depth > 1 && SKIPPED_SUBFOLDERS.contains(&name.as_str()))
            || UNFINISHED_PREFIXES.iter().any(|p| name.starts_with(p));
    }
    // Partial downloads end in ".part", ".!qB" or ".crdownload" and are no video either.
    let path = Path::new(&name);
    let is_video = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|e| VIDEO_EXTENSIONS.contains(&e));
    !is_video
}

/// Drops trailers and other extras that lie next to their movie. On its own, a file with such a
/// name is what someone wants to watch.
pub fn drop_extras(files: &mut Vec<FoundFile>, unsettled: &HashSet<String>) {
    let main: HashSet<(String, String)> = files
        .iter()
        .map(|f| f.path.as_str())
        .chain(unsettled.iter().map(String::as_str))
        .map(folder_and_stem)
        .filter(|(_, stem)| !EXTRA.is_match(stem))
        .collect();
    files.retain(|file| {
        let (folder, stem) = folder_and_stem(&file.path);
        let Some(suffix) = EXTRA.find(&stem) else {
            return true;
        };
        let title = stem[..suffix.start()].trim_end();
        let is_in_own_folder = folder
            .rsplit('/')
            .next()
            .is_some_and(|f| f.starts_with(title));
        !main.iter().any(|(other, movie)| {
            *other == folder && (is_in_own_folder || movie.starts_with(title))
        })
    });
}

/// In lower case.
fn folder_and_stem(path: &str) -> (String, String) {
    let path = path.to_lowercase();
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    (folder.to_owned(), stem.to_owned())
}

pub fn is_sample(path: &Path, size_bytes: u64) -> bool {
    size_bytes < MAX_SAMPLE_BYTES
        && path
            .file_stem()
            .is_some_and(|stem| SAMPLE.is_match(&stem.to_string_lossy()))
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path
        .strip_prefix(root)
        .ok()?
        .iter()
        .map(OsStr::to_str)
        .collect();
    Some(parts?.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailer_is_an_extra_only_next_to_its_movie() {
        let mut files: Vec<FoundFile> = [
            "Movies/ATG Highlights Movie.mov",
            "Movies/ATG Mutten Trailer.mp4",
            "Movies/Dune.2021.1080p.mkv",
            "Movies/Dune-trailer.mp4",
            "Film (2010)/a8f3c9.mkv",
            "Film (2010)/Film-featurette.mkv",
            "Film (2010)/trailer.mp4",
            "Heat (1995)/Heat (1995)-trailer.mp4",
            "Trailer.mp4",
        ]
        .into_iter()
        .map(|path| FoundFile {
            path: path.into(),
            source: FileSource::Seafile(path.into()),
            size_bytes: 1,
            modified_at: DateTime::UNIX_EPOCH,
        })
        .collect();
        drop_extras(&mut files, &HashSet::new());
        let left: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            left,
            [
                "Movies/ATG Highlights Movie.mov",
                "Movies/ATG Mutten Trailer.mp4",
                "Movies/Dune.2021.1080p.mkv",
                "Film (2010)/a8f3c9.mkv",
                "Heat (1995)/Heat (1995)-trailer.mp4",
                "Trailer.mp4",
            ]
        );
    }
}
