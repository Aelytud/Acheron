/*
 * Pure decisions of the player: which subtitles to start with, which chapter can be skipped, when
 * the next episode is offered. No imports with side effects, so they are tested in plain node.
 */
import type { AudioTrack, Chapter, SubtitleTrack } from '../types/playback.js';

type LanguageCode = (language: string | null) => string | null;

export interface SubtitleWishes {
  audioLanguages: string[];
  subtitleLanguages: string[];
  subtitles: 'off' | 'foreign' | 'always';
}

/** The languages with the one of the account filled in, and those of the subtitles never empty. */
export function wishesOf(prefs: SubtitleWishes & { accountLanguage: string }): SubtitleWishes {
  const real = (list: string[]): string[] => [...new Set(list.map((l) => (l === 'auto' ? prefs.accountLanguage : l)))];
  const audio = real(prefs.audioLanguages);
  const audioLanguages = audio.length > 0 ? audio : [prefs.accountLanguage];
  return { audioLanguages, subtitleLanguages: prefs.subtitleLanguages.length > 0 ? real(prefs.subtitleLanguages) : audioLanguages, subtitles: prefs.subtitles };
}

/** Whole subtitles in the most wanted language there is. */
export function wantedSubtitle(tracks: SubtitleTrack[], languages: string[], code: LanguageCode): SubtitleTrack | null {
  for (const wanted of languages) {
    const hit = tracks.find((t) => !t.forced && code(t.language) === wanted);
    if (hit) return hit;
  }
  return null;
}

/** Tracks in the wanted languages first, the others in the order of the file. */
export function wantedFirst<T extends { language: string | null }>(tracks: T[], languages: string[], code: LanguageCode): T[] {
  const place = (t: T): number => {
    const at = languages.indexOf(code(t.language) ?? '');
    return at < 0 ? languages.length : at;
  };
  return [...tracks].sort((a, b) => place(a) - place(b));
}

/**
 * Subtitles to start with. Without whole ones there are still the forced ones (signs, foreign
 * dialogue) in the language that is spoken.
 */
export function initialSubtitle(
  tracks: SubtitleTrack[],
  audio: AudioTrack | null,
  wishes: SubtitleWishes,
  code: LanguageCode
): SubtitleTrack | null {
  const spoken = code(audio?.language ?? null);
  const understood = spoken === null || wishes.audioLanguages.includes(spoken);
  if (wishes.subtitles === 'off' || (wishes.subtitles === 'foreign' && understood)) {
    return tracks.find((t) => t.forced && spoken !== null && code(t.language) === spoken) ?? null;
  }
  return wantedSubtitle(tracks, wishes.subtitleLanguages, code);
}

function sameLanguage(a: string | null, b: string | null, code: LanguageCode): boolean {
  return a !== null && b !== null && (a === b || (code(a) !== null && code(a) === code(b)));
}

/**
 * The track of another file that fits an audio track chosen by hand. Indexes mean nothing there,
 * the language decides, and the label only between tracks of that language. `picked` is what the
 * server chose, it stays if it speaks the language already.
 */
export function matchAudio(tracks: AudioTrack[], chosen: AudioTrack, picked: number | null, code: LanguageCode): AudioTrack | null {
  const fitting = tracks.filter((t) =>
    chosen.language === null ? t.label !== '' && t.label === chosen.label : sameLanguage(t.language, chosen.language, code)
  );
  return fitting.find((t) => t.label === chosen.label) ?? fitting.find((t) => t.index === picked) ?? fitting[0] ?? null;
}

/** The same for subtitles: forced ones only stand in for forced ones. */
export function matchSubtitle(tracks: SubtitleTrack[], chosen: SubtitleTrack, code: LanguageCode): SubtitleTrack | null {
  const fitting = tracks.filter(
    (t) => t.forced === chosen.forced && (chosen.language === null ? t.label === chosen.label : sameLanguage(t.language, chosen.language, code))
  );
  return fitting.find((t) => t.label === chosen.label) ?? fitting[0] ?? null;
}

const INTRO = /\b(intro|opening|op|main titles?|title sequence)\b/i;
const CREDITS = /\b(credits|ending|outro|ed)\b/i;

export function skippableIntro(chapters: Chapter[], time: number): Chapter | null {
  return (
    chapters.find(
      (c) => c.title !== null && INTRO.test(c.title) && time >= c.startSecs && time < c.endSecs - 3
    ) ?? null
  );
}

/** Seconds the next episode is announced before it starts. */
export const COUNTDOWN_SECS = 15;

/** Second at which the next episode is offered: at the credits if they are marked, else at the end. */
export function nextOfferAt(duration: number, chapters: Chapter[]): number {
  const credits = chapters.find((c) => c.title !== null && CREDITS.test(c.title) && c.startSecs > duration * 0.7);
  return Math.max(0, credits ? Math.min(credits.startSecs, duration - COUNTDOWN_SECS) : duration - COUNTDOWN_SECS);
}
