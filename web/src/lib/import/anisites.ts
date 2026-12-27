/*
 * AniWorld and SerienStream: neither has an export, but both show what an account has watched. A
 * bookmark collects that on their page, so no password comes here, and hands it over to /import, or
 * saves it as a file.
 */
import type { Show } from './netflix.js';

interface Collected {
  acheron?: number;
  shows?: {
    name: string;
    imdb: string | null;
    inList: boolean;
    /** Season 0 holds the films. */
    views: { season: number; episode: number; name: string; at: string | null }[];
  }[];
}

/** `home` is the address of this Acheron, where the bookmark leads back to. */
export const bookmark = (code: string, home: string): string => `javascript:${encodeURIComponent(`{const ACHERON=${JSON.stringify(home)};${code}}`)}`;

export function readCollected(text: string, now = Date.now()): Show[] {
  let data: Collected | null = null;
  try {
    data = JSON.parse(text) as Collected;
  } catch {
    // The same answer as for any other file.
  }
  if (data?.acheron !== 1 || !Array.isArray(data.shows)) throw new Error('This is not what the bookmark collects.');
  let back = 0;
  // Without a day the order on their page still counts, newest first.
  const time = (at: string | null): string => at ?? new Date(now - ++back * 60_000).toISOString();
  return data.shows.flatMap((s): Show[] => {
    const views = s.views.map((v) => ({ season: v.season, number: v.episode, episode: v.name, at: time(v.at) })).sort((a, b) => b.at.localeCompare(a.at));
    const episodes = views.filter((v) => v.season > 0);
    // Their films of a series are titles of their own.
    const films = views.filter((v) => v.season === 0).map((v): Show => ({ kind: 'movie', name: v.episode || `${s.name} (film ${v.number})`, views: [{ season: null, episode: '', at: v.at }] }));
    const id = s.imdb && /^tt\d+$/.test(s.imdb) ? s.imdb : undefined;
    return episodes.length || s.inList ? [{ kind: 'series', name: s.name, id, inList: s.inList, views: episodes }, ...films] : films;
  });
}
