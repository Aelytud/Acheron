/*
 * The viewing activity of Netflix: a list with names and days that everyone can download, or the
 * longer one out of a data request. It holds no ids and no positions, so titles are found by name.
 */
import type { Episode } from '$lib/types/media.js';
import type { ImportVideo } from './types.js';

export interface Viewing {
  title: string;
  /** ISO time. */
  at: string;
  profile: string;
}
export interface Show {
  kind: 'movie' | 'series';
  name: string;
  /** IMDb id, where the source knows it. */
  id?: string;
  inList?: boolean;
  /** Day on which the whole series was marked as watched. */
  whole?: string;
  /** Newest first. */
  views: { season: number | null; episode: string; at: string; /** Place in the season, where it is known. */ number?: number | null }[];
}

/** Rows of a CSV file; quotes may hold commas, quotes and line breaks. */
export function parseCsv(text: string, separator = ','): string[][] {
  const rows: string[][] = [];
  let row: string[] = [], cell = '', quoted = false;
  const src = text.replace(/^\uFEFF/, '');
  for (let i = 0; i < src.length; i++) {
    const c = src[i]!;
    if (quoted) {
      if (c !== '"') cell += c;
      else if (src[i + 1] === '"') {
        cell += '"';
        i++;
      } else quoted = false;
    } else if (c === '"') quoted = true;
    else if (c === separator) {
      row.push(cell);
      cell = '';
    } else if (c === '\n' || c === '\r') {
      if (c === '\r' && src[i + 1] === '\n') i++;
      row.push(cell);
      if (row.some(Boolean)) rows.push(row);
      row = [];
      cell = '';
    } else cell += c;
  }
  row.push(cell);
  if (row.some(Boolean)) rows.push(row);
  return rows;
}

/** Netflix writes the day as the language of the account does; the whole list tells which way. */
export function dayReader(all: string[]): (day: string) => string | null {
  const split = (d: string) => /^(\d{1,2})([./-])(\d{1,2})\2(\d{2}|\d{4})\.?$/.exec(d.trim());
  const parts = all.map(split).filter((p) => p !== null);
  const dayFirst = parts.some((p) => Number(p[1]) > 12) || (!parts.some((p) => Number(p[3]) > 12) && parts.some((p) => p[2] === '.'));
  return (d) => {
    const p = split(d);
    let time: number;
    if (p) {
      const [first, second] = [Number(p[1]), Number(p[3])];
      const year = Number(p[4]) + (p[4]!.length === 2 ? 2000 : 0);
      const [month, day] = dayFirst ? [second, first] : [first, second];
      if (month < 1 || month > 12 || day < 1 || day > 31) return null;
      time = Date.UTC(year, month - 1, day, 12);
    } else {
      const m = /^(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{2}):(\d{2})(?::(\d{2}))?)?/.exec(d.trim());
      if (!m) return null;
      time = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]), Number(m[4] ?? 12), Number(m[5] ?? 0), Number(m[6] ?? 0));
    }
    return Number.isFinite(time) ? new Date(time).toISOString() : null;
  };
}

export function readActivity(text: string): Viewing[] {
  const [head, ...rows] = parseCsv(text);
  const column = (name: string) => head?.findIndex((h) => h.trim().toLowerCase() === name) ?? -1;
  // The short list has two columns, named in the language of the account.
  const isLong = column('start time') >= 0;
  const title = column('title') >= 0 ? column('title') : 0;
  const day = isLong ? column('start time') : column('date') >= 0 ? column('date') : 1;
  if (!head || (!isLong && head.length !== 2)) throw new Error('This is not the viewing activity of Netflix.');
  const extra = column('supplemental video type'), length = column('duration'), profile = column('profile name');
  const read = dayReader(rows.map((r) => r[day] ?? ''));
  const out: Viewing[] = [];
  for (const r of rows) {
    const name = r[title]?.trim(), at = read(r[day] ?? '');
    // Trailers and what ran for less than two minutes say nothing.
    if (!name || !at || (extra >= 0 && r[extra]?.trim())) continue;
    if (length >= 0 && /^00:0[01]:/.test(r[length] ?? '')) continue;
    out.push({ title: name, at, profile: profile >= 0 ? (r[profile] ?? '') : '' });
  }
  if (!out.length) throw new Error('This file holds no titles that were watched.');
  return out.sort((a, b) => b.at.localeCompare(a.at));
}

const SEASON = /^(?:season|staffel|saison|temporada|stagione|seizoen|sezon|part|teil|partie|parte|volume|book|buch|series|chapter)\s+(\d{1,3})\b/i;
const ONLY_SEASON = /^(?:limited series|mini-?series?|miniserie|the complete series|die komplette serie)$/i;

/** Views grouped into films and series. */
export function groupViews(list: Viewing[]): Show[] {
  const firsts = new Map<string, Set<string>>();
  for (const v of list) {
    const [first = '', ...rest] = v.title.split(': ');
    if (rest.length) firsts.set(first, (firsts.get(first) ?? new Set()).add(rest.join(': ')));
  }
  const out = new Map<string, Show>();
  const add = (kind: Show['kind'], name: string, view: Show['views'][number]) => {
    const key = `${kind} ${name}`;
    const show = out.get(key) ?? { kind, name, views: [] };
    show.views.push(view);
    out.set(key, show);
  };
  for (const v of list) {
    const parts = v.title.split(': ');
    // "Show: Season 2: Name". A film such as "Kill Bill: Volume 1" has nothing behind it.
    const at = parts.findIndex((p, i) => i > 0 && i < parts.length - 1 && (SEASON.test(p) || ONLY_SEASON.test(p)));
    if (at > 0) add('series', parts.slice(0, at).join(': '), { season: Number(SEASON.exec(parts[at]!)?.[1] ?? 1), episode: parts.slice(at + 1).join(': '), at: v.at });
    // Without a season many different names behind the same title are episodes too.
    else if (parts.length > 1 && (firsts.get(parts[0]!)?.size ?? 0) >= 4) add('series', parts[0]!, { season: null, episode: parts.slice(1).join(': '), at: v.at });
    else add('movie', v.title, { season: null, episode: '', at: v.at });
  }
  return [...out.values()];
}

export const plain = (s: string): string =>
  s.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().replace(/&/g, ' and ').replace(/[^\p{L}\p{N}]+/gu, ' ').replace(/^(the|a|an|der|die|das) /, '').trim();

const NUMBERED = /^(?:episode|folge|chapter|kapitel|teil|part|episodio|épisode|aflevering|pilot)\s*(\d{1,3})?$/i;

/**
 * Which episodes were watched. Names that the catalog has decide, then numbers. Where names are
 * in another language, the rest is counted in the order in which it was watched.
 */
export function matchEpisodes(views: Show['views'], episodes: Pick<Episode, 'videoId' | 'season' | 'episode' | 'name'>[]): { videos: ImportVideo[]; counted: number; missing: number } {
  const found = new Map<string, string>();
  let counted = 0, missing = 0;
  const seasons = new Map<number | null, Show['views']>();
  for (const v of views) seasons.set(v.season, [...(seasons.get(v.season) ?? []), v]);
  for (const [season, seen] of seasons) {
    const all = episodes.filter((e) => (season === null ? e.season > 0 : e.season === season)).toSorted((a, b) => a.season - b.season || a.episode - b.episode);
    const latest = new Map<string, { at: string; name: string; number: number | null }>();
    // Oldest first, so the order is the one in which they were seen.
    for (const v of seen.toReversed()) latest.set(`${v.number ?? ''} ${v.episode}`, { at: v.at, name: v.episode, number: v.number ?? null });
    const rest: string[] = [];
    for (const { at, name, number: place } of latest.values()) {
      const number = place ?? NUMBERED.exec(name)?.[1];
      const hit = (plain(name) ? all.find((e) => plain(e.name) === plain(name)) : undefined) ?? (number && season !== null ? all.find((e) => e.episode === Number(number)) : undefined);
      if (hit) found.set(hit.videoId, at);
      else rest.push(at);
    }
    if (season === null) {
      missing += rest.length;
      continue;
    }
    const free = all.filter((e) => !found.has(e.videoId));
    rest.forEach((at, i) => {
      const e = free[i];
      if (!e) return void missing++;
      found.set(e.videoId, at);
      counted++;
    });
  }
  return { videos: [...found].map(([videoId, at]) => ({ videoId, watched: true, at })), counted, missing };
}
