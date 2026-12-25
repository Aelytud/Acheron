//! Which pictures of a video stand for it.

use std::path::Path;

use acheron_core::media::Scene;
use acheron_core::playback::{Canvas, Chapter, Look, PlaybackInput, Shot};
use acheron_core::{CoreError, CoreResult};
use tokio::sync::Semaphore;

use crate::frame;
use crate::probe::Media;
use crate::still::{Still, Verdict, common_bars};

const MAX_SCENES: usize = 8;
const MAX_CHAPTERS: usize = 12;
/// A scene for each of these at most, so that a clip does not show ten times the same.
const SCENE_SECS: f64 = 6.0;
/// Pictures looked at per scene.
const TRIES: usize = 3;
/// Places for the bars alone.
const BAR_PLACES: [f64; 5] = [0.12, 0.3, 0.46, 0.62, 0.8];
/// For files whose length is not known.
const FALLBACK_SECS: f64 = 90.0;
/// Below this nobody wants to see a picture: black, blurred or plain.
const MIN_SCORE: f32 = 0.3;

/// Runs ffmpeg with one permit for each picture, so that a long search does not block others.
pub struct Eye<'a> {
    pub ffmpeg: &'a Path,
    pub permits: &'a Semaphore,
}

/// Part of the video from which one picture is taken.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    start: f64,
    end: f64,
    title: Option<String>,
}

struct Seen {
    part: usize,
    at_secs: f64,
    still: Still,
    verdict: Verdict,
}

/// Chapters if the file has useful ones, else equal parts. Opening and end credits are left out.
fn parts(duration: f64, chapters: &[Chapter]) -> Vec<Part> {
    let real: Vec<&Chapter> = chapters
        .iter()
        .filter(|c| c.end_secs - c.start_secs >= 2.0 && c.start_secs < duration)
        .collect();
    if real.len() >= 3 {
        let step = real.len().div_ceil(MAX_CHAPTERS);
        return real
            .into_iter()
            .step_by(step)
            .map(|c| Part {
                start: c.start_secs,
                end: c.end_secs.min(duration),
                title: c.title.clone(),
            })
            .collect();
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = ((duration / SCENE_SECS) as usize).clamp(1, MAX_SCENES);
    let (from, to) = (duration * 0.03, duration * 0.95);
    let length = (to - from) / count as f64;
    (0..count)
        .map(|n| Part {
            start: from + length * n as f64,
            end: from + length * (n + 1) as f64,
            title: None,
        })
        .collect()
}

impl Eye<'_> {
    async fn small(&self, input: &PlaybackInput, at: f64) -> CoreResult<Still> {
        let _permit = self.permits.acquire().await.map_err(anyhow::Error::from)?;
        frame::small(self.ffmpeg, input, at, true).await
    }

    pub async fn canvas(&self, input: &PlaybackInput, media: &Media) -> Canvas {
        let duration = media.duration_secs.unwrap_or(FALLBACK_SECS);
        let mut stills = Vec::new();
        for place in BAR_PLACES {
            stills.extend(self.small(input, duration * place).await.ok());
        }
        canvas(media, &stills)
    }

    pub async fn look(&self, input: &PlaybackInput, media: &Media) -> CoreResult<Look> {
        let duration = media.duration_secs.unwrap_or(FALLBACK_SECS);
        let parts = parts(duration, &media.chapters);
        let mut stills: Vec<(usize, f64, Still)> = Vec::new();
        for (n, part) in parts.iter().enumerate() {
            for attempt in 1..=TRIES {
                let at = part.start + (part.end - part.start) * attempt as f64 / (TRIES + 1) as f64;
                let Ok(still) = self.small(input, at).await else {
                    continue;
                };
                // Between two keyframes every place gives the first one.
                if !stills.iter().any(|(_, _, known)| *known == still) {
                    stills.push((n, at, still));
                }
            }
        }
        let canvas = canvas(media, stills.iter().map(|(_, _, still)| still));
        let of = canvas.clone();
        let seen = tokio::task::spawn_blocking(move || {
            stills
                .into_iter()
                .map(|(part, at_secs, still)| {
                    let still = still.without_bars(&of);
                    Seen {
                        part,
                        at_secs,
                        verdict: still.judge(),
                        still,
                    }
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(anyhow::Error::from)?;
        choose(&seen, &parts, duration, canvas)
            .ok_or_else(|| CoreError::Upstream("No picture of the video could be used.".into()))
    }
}

fn canvas<'a>(media: &Media, stills: impl IntoIterator<Item = &'a Still>) -> Canvas {
    let (left, right, top, bottom) = common_bars(stills.into_iter().filter_map(Still::bars));
    let video = media.video.as_ref();
    Canvas {
        left,
        right,
        top,
        bottom,
        hdr: video.and_then(|v| v.hdr).map(str::to_owned),
        interlaced: video.is_some_and(|v| v.interlaced),
        duration_secs: media.duration_secs,
    }
}

fn shot(seen: &Seen) -> Shot {
    Shot {
        at_secs: seen.at_secs,
        keyframe: true,
        focus: Some(seen.verdict.focus),
    }
}

fn choose(seen: &[Seen], parts: &[Part], duration: f64, canvas: Canvas) -> Option<Look> {
    let best = |score: &dyn Fn(&Seen) -> f32| {
        seen.iter().max_by(|a, b| {
            score(a)
                .total_cmp(&score(b))
                .then(b.at_secs.total_cmp(&a.at_secs))
        })
    };
    // The end is not given away, and what comes early is what the video is about.
    let early = |s: &Seen| {
        if s.at_secs > duration * 0.7 { 0.8 } else { 1.0 }
    };
    let background = best(&|s| s.verdict.score * early(s))?;
    // A poster is narrow: one face fills it well, a group does not fit.
    let poster = best(&|s| {
        let portrait = match s.verdict.face {
            Some(share) if (0.2..=0.7).contains(&share) => 0.2,
            _ => 0.0,
        };
        let same = if std::ptr::eq(s, background) {
            0.12
        } else {
            0.0
        };
        (s.verdict.score + portrait - same) * early(s)
    })?;
    let mut scenes: Vec<(Scene, Shot, &Seen)> = Vec::new();
    for (n, part) in parts.iter().enumerate() {
        let Some(best) = seen
            .iter()
            .filter(|s| s.part == n && s.verdict.score >= MIN_SCORE)
            .max_by(|a, b| a.verdict.score.total_cmp(&b.verdict.score))
        else {
            continue;
        };
        // A chapter is worth its place even if it looks like the one before.
        let is_known = scenes
            .iter()
            .any(|(_, _, s)| s.still.resembles(&best.still));
        if part.title.is_none() && is_known {
            continue;
        }
        let is_chapter = part.title.is_some();
        let scene = Scene {
            at_secs: if is_chapter { part.start } else { best.at_secs },
            title: part.title.clone(),
        };
        scenes.push((scene, shot(best), best));
    }
    // A single scene says less than the picture above it.
    if scenes.len() < 3 {
        scenes.clear();
    }
    Some(Look {
        background: shot(background),
        poster: shot(poster),
        scenes: scenes
            .into_iter()
            .map(|(scene, shot, _)| (scene, shot))
            .collect(),
        canvas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use acheron_core::media::Focus;

    fn chapter(start_secs: f64, end_secs: f64) -> Chapter {
        Chapter {
            title: Some(format!("At {start_secs}")),
            start_secs,
            end_secs,
        }
    }

    #[test]
    fn a_video_is_divided_by_chapters_or_time() {
        assert_eq!(parts(4.0, &[]).len(), 1);
        assert_eq!(parts(30.0, &[]).len(), 5);
        let long = parts(7200.0, &[]);
        assert_eq!(long.len(), MAX_SCENES);
        assert!(long[0].start > 200.0 && long[7].end < 7000.0);
        // Two chapters are a film and its credits.
        let two = [chapter(0.0, 90.0), chapter(90.0, 100.0)];
        assert!(parts(100.0, &two)[0].title.is_none());
        let many: Vec<_> = (0..30)
            .map(|n| chapter(f64::from(n) * 60.0, f64::from(n + 1) * 60.0))
            .collect();
        let found = parts(1800.0, &many);
        assert_eq!(found.len(), 10);
        assert_eq!(found[1].title.as_deref(), Some("At 180"));
    }

    fn seen(part: usize, at_secs: f64, score: f32, face: Option<f32>) -> Seen {
        let shade = u8::try_from(part * 60).unwrap();
        Seen {
            part,
            at_secs,
            still: Still {
                width: 2,
                height: 1,
                rgb: vec![shade; 6],
            },
            verdict: Verdict {
                score,
                focus: Focus { x: 50, y: 30 },
                face,
            },
        }
    }

    #[test]
    fn poster_background_and_scenes_are_the_best_of_their_kind() {
        let parts = parts(100.0, &[]).into_iter().take(4).collect::<Vec<_>>();
        let seen = [
            seen(0, 5.0, 0.1, None),
            seen(1, 20.0, 0.9, None),
            seen(1, 24.0, 0.8, Some(0.4)),
            seen(2, 40.0, 0.5, None),
            seen(3, 90.0, 1.0, None),
        ];
        let look = choose(&seen, &parts, 100.0, Canvas::default()).unwrap();
        assert_eq!(look.background.at_secs, 20.0);
        assert_eq!(look.poster.at_secs, 24.0);
        let places: Vec<_> = look.scenes.iter().map(|(s, _)| s.at_secs).collect();
        assert_eq!(places, [20.0, 40.0, 90.0]);
        assert!(choose(&[], &parts, 100.0, Canvas::default()).is_none());
        let few = choose(&seen[..3], &parts, 100.0, Canvas::default()).unwrap();
        assert_eq!(few.scenes, []);
    }
}
