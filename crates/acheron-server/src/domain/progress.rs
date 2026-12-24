//! Where a person continues watching.

use acheron_core::media::{Episode, MediaKind};
use acheron_core::user::Progress;
use chrono::{DateTime, Utc};
use serde::Serialize;

/// Below these limits a title was only opened by accident.
const STARTED_SECS: f64 = 60.0;
const STARTED_SHARE: f64 = 0.02;
/// Resuming a little earlier helps to find back into the scene.
const REWIND_SECS: f64 = 5.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextUp {
    pub video_id: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub position_secs: f64,
}

#[derive(Debug, PartialEq)]
pub enum Continue<'a> {
    /// An unfinished video.
    Resume(&'a Progress),
    /// The episode after a finished one.
    Next {
        episode: &'a Episode,
        after: &'a Progress,
    },
}

pub fn is_started(position_secs: f64, duration_secs: f64) -> bool {
    position_secs >= STARTED_SECS
        && (duration_secs <= 0.0 || position_secs / duration_secs >= STARTED_SHARE)
}

/// Unfinished and far enough to be offered again.
pub fn is_resumable(p: &Progress) -> bool {
    !p.watched && is_started(p.position_secs, p.duration_secs)
}

/// Second at which playback resumes.
pub fn resume_position(progress: Option<&Progress>) -> f64 {
    match progress {
        Some(p) if !p.watched && !Progress::is_finished(p.position_secs, p.duration_secs) => {
            (p.position_secs - REWIND_SECS).max(0.0)
        }
        _ => 0.0,
    }
}

/// Released regular episodes (no specials) after `(season, episode)`, in order.
fn episodes_after(
    episodes: &[Episode],
    after: (u32, u32),
    now: DateTime<Utc>,
) -> impl Iterator<Item = &Episode> {
    let mut rest: Vec<_> = episodes
        .iter()
        .filter(|e| e.season > 0 && (e.season, e.episode) > after)
        .filter(|e| e.released_at.is_none_or(|at| at <= now))
        .collect();
    rest.sort_by_key(|e| (e.season, e.episode));
    rest.into_iter()
}

/// The episode played after `video_id`; nothing follows a special.
pub fn following_episode<'a>(
    episodes: &'a [Episode],
    video_id: &str,
    now: DateTime<Utc>,
) -> Option<&'a Episode> {
    let current = episodes
        .iter()
        .find(|e| e.video_id == video_id && e.season > 0)?;
    episodes_after(episodes, (current.season, current.episode), now).next()
}

/// Continues a series at the video watched last. Accidentally opened episodes and finished
/// specials say nothing about the place in the series and are passed over.
pub fn continue_series<'a>(
    episodes: &'a [Episode],
    progress: &'a [Progress],
    now: DateTime<Utc>,
) -> Option<Continue<'a>> {
    let last = progress
        .iter()
        .filter(|p| is_resumable(p) || (p.watched && p.season.is_some_and(|s| s > 0)))
        .max_by_key(|p| (p.updated_at, p.season, p.episode))?;
    if !last.watched {
        return Some(Continue::Resume(last));
    }
    let place = (last.season?, last.episode?);
    let watched = |e: &&Episode| {
        progress
            .iter()
            .any(|p| p.watched && p.video_id == e.video_id)
    };
    episodes_after(episodes, place, now)
        .find(|e| !watched(e))
        .map(|episode| Continue::Next {
            episode,
            after: last,
        })
}

/// Target of the play button of a title; `None` for a series watched to the end.
pub fn next_up(
    kind: MediaKind,
    title_id: &str,
    episodes: &[Episode],
    progress: &[Progress],
    now: DateTime<Utc>,
) -> Option<NextUp> {
    let resume = |p: &Progress| NextUp {
        video_id: p.video_id.clone(),
        season: p.season,
        episode: p.episode,
        position_secs: p.position_secs,
    };
    let start = |e: &Episode| NextUp {
        video_id: e.video_id.clone(),
        season: Some(e.season),
        episode: Some(e.episode),
        position_secs: 0.0,
    };
    if kind == MediaKind::Movie {
        let unfinished = progress
            .iter()
            .find(|p| p.video_id == title_id && !p.watched);
        return Some(unfinished.map_or_else(
            || NextUp {
                video_id: title_id.to_owned(),
                season: None,
                episode: None,
                position_secs: 0.0,
            },
            resume,
        ));
    }
    match continue_series(episodes, progress, now) {
        Some(Continue::Resume(p)) => Some(resume(p)),
        Some(Continue::Next { episode, .. }) => Some(start(episode)),
        None if progress.iter().any(|p| p.watched && p.season != Some(0)) => None,
        None => progress
            .iter()
            .filter(|p| !p.watched)
            .max_by_key(|p| p.updated_at)
            .map(resume)
            .or_else(|| {
                episodes_after(episodes, (0, u32::MAX), now)
                    .next()
                    .map(start)
            }),
    }
}

/// Entry of the "Continue watching" row for an episode that was not started yet.
pub fn upcoming(episode: &Episode, after: &Progress) -> Progress {
    Progress {
        video_id: episode.video_id.clone(),
        season: Some(episode.season),
        episode: Some(episode.episode),
        episode_name: Some(episode.name.clone()),
        position_secs: 0.0,
        duration_secs: 0.0,
        watched: false,
        ..after.clone()
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    fn episode(season: u32, number: u32, released_in_days: i64) -> Episode {
        Episode {
            video_id: format!("tt1:{season}:{number}"),
            season,
            episode: number,
            name: format!("Episode {number}"),
            overview: None,
            thumbnail: None,
            released_at: Some(now() + TimeDelta::days(released_in_days)),
        }
    }

    fn entry(season: u32, number: u32, position: f64, minutes_ago: i64) -> Progress {
        Progress {
            title_id: "tt1".into(),
            kind: MediaKind::Series,
            video_id: format!("tt1:{season}:{number}"),
            season: Some(season),
            episode: Some(number),
            name: "Show".into(),
            episode_name: None,
            poster: None,
            background: None,
            position_secs: position,
            duration_secs: 1000.0,
            watched: Progress::is_finished(position, 1000.0),
            binge_group: Some("group".into()),
            updated_at: now() - TimeDelta::minutes(minutes_ago),
        }
    }

    fn show() -> Vec<Episode> {
        vec![
            episode(1, 1, -30),
            episode(1, 2, -20),
            episode(2, 1, -10),
            episode(2, 2, 5),
            episode(0, 1, -40),
        ]
    }

    fn next_id(progress: &[Progress]) -> Option<String> {
        next_up(MediaKind::Series, "tt1", &show(), progress, now()).map(|n| n.video_id)
    }

    #[test]
    fn a_new_series_starts_with_the_first_regular_episode() {
        assert_eq!(next_id(&[]).as_deref(), Some("tt1:1:1"));
    }

    #[test]
    fn finished_episodes_lead_to_the_next_one_across_seasons() {
        assert_eq!(
            next_id(&[entry(1, 1, 950.0, 1)]).as_deref(),
            Some("tt1:1:2")
        );
        assert_eq!(
            next_id(&[entry(1, 2, 950.0, 1)]).as_deref(),
            Some("tt1:2:1")
        );
    }

    #[test]
    fn unreleased_episodes_are_not_offered() {
        assert_eq!(next_id(&[entry(2, 1, 950.0, 1)]), None);
        assert_eq!(following_episode(&show(), "tt1:2:1", now()), None);
    }

    #[test]
    fn specials_neither_follow_nor_lead() {
        assert_eq!(following_episode(&show(), "tt1:0:1", now()), None);
        let progress = [entry(0, 1, 950.0, 1), entry(1, 1, 950.0, 9)];
        assert_eq!(next_id(&progress).as_deref(), Some("tt1:1:2"));
    }

    #[test]
    fn an_episode_opened_by_accident_does_not_move_the_place() {
        let progress = [entry(2, 1, 30.0, 1), entry(1, 1, 950.0, 9)];
        assert_eq!(next_id(&progress).as_deref(), Some("tt1:1:2"));
    }

    #[test]
    fn already_watched_episodes_are_passed_over() {
        let progress = [entry(1, 1, 950.0, 1), entry(1, 2, 950.0, 9)];
        assert_eq!(next_id(&progress).as_deref(), Some("tt1:2:1"));
    }

    #[test]
    fn an_unfinished_episode_is_resumed() {
        let progress = [entry(1, 2, 400.0, 1), entry(1, 1, 950.0, 9)];
        let next = next_up(MediaKind::Series, "tt1", &show(), &progress, now()).unwrap();
        assert_eq!(next.video_id, "tt1:1:2");
        assert!((next.position_secs - 400.0).abs() < f64::EPSILON);
    }

    #[test]
    fn started_needs_a_minute_and_two_percent() {
        assert!(!is_started(59.0, 1000.0));
        assert!(!is_started(100.0, 7200.0));
        assert!(is_started(150.0, 7200.0));
        assert!(is_started(61.0, 0.0));
    }

    #[test]
    fn resuming_goes_back_a_little_and_restarts_finished_videos() {
        assert!((resume_position(Some(&entry(1, 1, 400.0, 1))) - 395.0).abs() < f64::EPSILON);
        assert!(resume_position(Some(&entry(1, 1, 2.0, 1))).abs() < f64::EPSILON);
        assert!(resume_position(Some(&entry(1, 1, 950.0, 1))).abs() < f64::EPSILON);
        assert!(resume_position(None).abs() < f64::EPSILON);
    }
}
