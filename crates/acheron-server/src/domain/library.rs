//! Titles, videos and streams made of library files.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use acheron_core::media::{Episode, LibraryFile, MediaKind, TitleDetail, TitleSummary};
use acheron_core::stream::{StreamInfo, StreamOrigin};
use uuid::Uuid;

/// Prefix of the stream id of a library file.
const STREAM_PREFIX: &str = "library:";

pub fn summary(file: &LibraryFile) -> TitleSummary {
    TitleSummary {
        id: file.effective_title_id(),
        kind: file.kind,
        name: file
            .title_name
            .clone()
            .unwrap_or_else(|| file.parsed_name.clone()),
        poster: file.title_poster.clone(),
        background: None,
        logo: None,
        description: None,
        year: file.parsed_year.map(|y| y.to_string()),
        rating: None,
        genres: Vec::new(),
        traits: acheron_core::media::Traits::default(),
    }
}

/// One entry per title, the title with the newest file first.
fn titles(files: &[LibraryFile]) -> Vec<TitleSummary> {
    newest_by(files, LibraryFile::effective_title_id)
}

/// Like [`titles`], but the unmatched episodes of a series share the entry of the newest one, so
/// that a single series cannot fill the row.
pub fn recent_titles(files: &[LibraryFile]) -> Vec<TitleSummary> {
    newest_by(files, |file| {
        if file.title_id.is_none() && file.kind == MediaKind::Series {
            (Some(&file.folder), file.parsed_name.to_lowercase())
        } else {
            (None, file.effective_title_id())
        }
    })
}

/// Titles besides the one the `own` files belong to; those next to it on the disk come first.
pub fn neighbours(files: &[LibraryFile], own: &[LibraryFile]) -> Vec<TitleSummary> {
    let ids: HashSet<Uuid> = own.iter().map(|f| f.id).collect();
    let titles: HashSet<String> = own.iter().map(LibraryFile::effective_title_id).collect();
    let others: Vec<_> = files
        .iter()
        .filter(|f| !ids.contains(&f.id) && !titles.contains(&f.effective_title_id()))
        .cloned()
        .collect();
    let place = |f: &LibraryFile| {
        let parent = f.path.rsplit_once('/').map_or("", |(parent, _)| parent);
        (f.folder.clone(), parent.to_owned())
    };
    let near: HashSet<_> = own.iter().map(place).collect();
    let near: HashSet<String> = others
        .iter()
        .filter(|f| near.contains(&place(f)))
        .map(LibraryFile::effective_title_id)
        .collect();
    let mut titles = recent_titles(&others);
    titles.sort_by_key(|t| !near.contains(&t.id));
    titles
}

fn newest_by<'a, K: Eq + Hash>(
    files: &'a [LibraryFile],
    key: impl Fn(&'a LibraryFile) -> K,
) -> Vec<TitleSummary> {
    let mut newest: HashMap<K, &LibraryFile> = HashMap::new();
    for file in files {
        newest
            .entry(key(file))
            .and_modify(|known| {
                if file.added_at > known.added_at {
                    *known = file;
                }
            })
            .or_insert(file);
    }
    let mut titles: Vec<_> = newest.into_values().collect();
    titles.sort_by_key(|f| (Reverse(f.added_at), f.id));
    titles.into_iter().map(summary).collect()
}

/// Library titles whose name contains every word of the query.
pub fn search(files: &[LibraryFile], query: &str) -> Vec<TitleSummary> {
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    titles(files)
        .into_iter()
        .filter(|t| {
            let name = t.name.to_lowercase();
            words.iter().all(|w| name.contains(w))
        })
        .collect()
}

/// Title built from its files alone: unmatched files, and any title while metadata is down.
pub fn detail(files: &[LibraryFile]) -> Option<TitleDetail> {
    let first = files.first()?;
    let mut episodes: Vec<Episode> = Vec::new();
    if first.kind == MediaKind::Series {
        for file in files {
            let (season, number) = (file.season.unwrap_or(1), file.episode.unwrap_or(1));
            if !episodes
                .iter()
                .any(|e| (e.season, e.episode) == (season, number))
            {
                episodes.push(Episode {
                    video_id: video_id(file, &[]),
                    season,
                    episode: number,
                    name: format!("Episode {number}"),
                    overview: None,
                    thumbnail: None,
                    released_at: None,
                });
            }
        }
        episodes.sort_by_key(|e| (e.season == 0, e.season, e.episode));
    }
    Some(TitleDetail {
        summary: summary(first),
        runtime: None,
        cast: Vec::new(),
        directors: Vec::new(),
        writers: Vec::new(),
        country: None,
        awards: None,
        released_at: None,
        trailer: None,
        episodes,
    })
}

/// Id of the video in the file. Addons number videos differently (`kitsu:1:5` has no season),
/// so the episode list decides; `<title>:<season>:<episode>` is the usual form.
pub fn video_id(file: &LibraryFile, episodes: &[Episode]) -> String {
    let title_id = file.effective_title_id();
    if file.kind == MediaKind::Movie || file.title_id.is_none() {
        return title_id;
    }
    let (season, episode) = (file.season.unwrap_or(1), file.episode.unwrap_or(1));
    episodes
        .iter()
        .find(|e| (e.season, e.episode) == (season, episode))
        .map_or_else(
            || format!("{title_id}:{season}:{episode}"),
            |e| e.video_id.clone(),
        )
}

/// Files with the video, the best picture first.
pub fn files_of_video(
    files: &[LibraryFile],
    video: &str,
    episodes: &[Episode],
) -> Vec<LibraryFile> {
    let mut found: Vec<_> = files
        .iter()
        .filter(|f| video_id(f, episodes) == video)
        .cloned()
        .collect();
    found.sort_by_key(|f| Reverse((lines(f.resolution.as_deref()), f.size_bytes)));
    found
}

/// `1080p` as 1080.
fn lines(resolution: Option<&str>) -> u32 {
    resolution
        .and_then(|r| r.trim_end_matches(['p', 'i']).parse().ok())
        .unwrap_or(0)
}

pub fn stream(file: &LibraryFile) -> StreamInfo {
    StreamInfo {
        id: format!("{STREAM_PREFIX}{}", file.id),
        origin: StreamOrigin::Library,
        filename: file.path.rsplit('/').next().map(str::to_owned),
        resolution: file.resolution.clone(),
        quality: None,
        encode: file.video_codec.as_deref().map(codec_name),
        visual_tags: Vec::new(),
        audio_tags: Vec::new(),
        languages: file.audio_languages.clone(),
        size_bytes: Some(file.size_bytes),
        addon: None,
        service: None,
        cached: Some(true),
        binge_group: None,
    }
}

/// True for ids made by [`stream`].
pub fn is_library_stream(stream_id: &str) -> bool {
    stream_id.starts_with(STREAM_PREFIX)
}

/// ffmpeg codec name in the spelling AIOStreams uses.
fn codec_name(codec: &str) -> String {
    match codec {
        "h264" => "AVC".to_owned(),
        other => other.to_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;

    use super::*;

    fn file(title: Option<&str>, season: u32, episode: u32, added: i64) -> LibraryFile {
        LibraryFile {
            id: Uuid::new_v4(),
            folder: "Series".into(),
            path: format!("Show/S{season}E{episode}.mkv"),
            size_bytes: 10,
            modified_at: DateTime::UNIX_EPOCH,
            added_at: DateTime::from_timestamp(added, 0).unwrap(),
            duration_secs: None,
            resolution: Some("1080p".into()),
            video_codec: Some("h264".into()),
            audio_languages: vec!["de".into()],
            parsed_name: "Some Show".into(),
            parsed_year: None,
            kind: MediaKind::Series,
            season: Some(season),
            episode: Some(episode),
            title_id: title.map(Into::into),
            title_name: title.map(|t| format!("Name of {t}")),
            title_poster: None,
            match_locked: false,
            missing_since: None,
        }
    }

    #[test]
    fn recent_titles_have_one_entry_each_newest_first() {
        let files = [
            file(Some("a"), 1, 1, 1),
            file(Some("b"), 1, 1, 5),
            file(Some("a"), 1, 2, 9),
        ];
        let ids: Vec<_> = recent_titles(&files).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["a", "b"]);
    }

    #[test]
    fn neighbours_on_the_disk_come_first() {
        let at = |path: &str, added| LibraryFile {
            path: path.into(),
            kind: MediaKind::Movie,
            ..file(None, 1, 1, added)
        };
        let own = at("2024/a.mp4", 1);
        let near = at("2024/b.mp4", 2);
        let far = at("2023/c.mp4", 9);
        let files = [own.clone(), near.clone(), far.clone()];
        let ids: Vec<_> = neighbours(&files, &[own])
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, [near.effective_title_id(), far.effective_title_id()]);
    }

    #[test]
    fn unmatched_episodes_share_an_entry_per_folder_and_name() {
        let newest = file(None, 1, 3, 9);
        let elsewhere = LibraryFile {
            folder: "Other".into(),
            ..file(None, 1, 1, 5)
        };
        let video = |added| LibraryFile {
            kind: MediaKind::Movie,
            ..file(None, 1, 1, added)
        };
        let files = [
            file(None, 1, 1, 1),
            newest.clone(),
            elsewhere.clone(),
            video(3),
            video(2),
        ];
        let recent = recent_titles(&files);
        assert_eq!(recent.len(), 4);
        assert_eq!(recent[0].id, newest.effective_title_id());
        assert_eq!(recent[1].id, elsewhere.effective_title_id());
        // Every episode can still be found.
        assert_eq!(search(&files, "some show").len(), 5);
    }

    #[test]
    fn search_needs_every_word() {
        let files = [file(None, 1, 1, 1), file(Some("b"), 1, 1, 5)];
        assert_eq!(search(&files, "SHOW some").len(), 1);
        assert_eq!(search(&files, "show other").len(), 0);
    }

    #[test]
    fn the_episode_list_decides_the_video_id() {
        let f = file(Some("kitsu:1"), 1, 5, 1);
        assert_eq!(video_id(&f, &[]), "kitsu:1:1:5");
        let mut episodes = detail(std::slice::from_ref(&f)).unwrap().episodes;
        episodes[0].video_id = "kitsu:1:5".into();
        assert_eq!(video_id(&f, &episodes), "kitsu:1:5");
        assert_eq!(files_of_video(&[f], "kitsu:1:5", &episodes).len(), 1);
    }

    #[test]
    fn the_best_picture_comes_first() {
        let small = LibraryFile {
            resolution: Some("720p".into()),
            size_bytes: 99,
            ..file(Some("a"), 1, 1, 1)
        };
        let large = file(Some("a"), 1, 1, 1);
        let files = [small, large.clone()];
        assert_eq!(files_of_video(&files, "a:1:1", &[])[0].id, large.id);
    }

    #[test]
    fn an_unmatched_file_is_its_own_title() {
        let f = file(None, 2, 3, 1);
        let title = detail(std::slice::from_ref(&f)).unwrap();
        assert_eq!(title.summary.name, "Some Show");
        assert_eq!(title.episodes[0].video_id, title.summary.id);
        assert_eq!(title.episodes[0].season, 2);
    }

    #[test]
    fn streams_show_the_file_name_without_its_folder() {
        let info = stream(&file(None, 1, 1, 1));
        assert_eq!(info.filename.as_deref(), Some("S1E1.mkv"));
        assert_eq!(info.encode.as_deref(), Some("AVC"));
        assert!(is_library_stream(&info.id));
    }
}
