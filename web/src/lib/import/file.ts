/*
 * Lists of other services: Prime Video, the history of Trakt, or any table with names and days.
 * Nobody describes their columns, so they are recognised by their names.
 */
import { isoTime, type Seen } from './collect.ts';
import { dayReader, groupViews, parseCsv, type Show, type Viewing } from './netflix.ts';

export interface FileRow {
  title: string;
  episode: string;
  season: number | null;
  number: number | null;
  kind: Show['kind'] | null;
  at: string;
  profile: string;
}
export interface Read {
  rows: FileRow[];
  /** Titles with ids, which need no search. */
  seen: Seen[];
}

const COLUMNS = {
  date: /^(date ?watched|playback ?start|start ?(date ?)?time|watched ?(at|on|date)|last ?watched|date|datum|angesehen|gesehen|zeitpunkt|timestamp|time$|wann)/,
  episode: /^(episode ?(title|name)|folgen?(titel|name)|episodentitel)/,
  number: /^(episode ?(number|nr|no)?|folge(nnummer)?)$/,
  season: /^(season ?(number|nr|no)?|staffel(nummer)?)$/,
  profile: /^(profile?( ?name)?|profilname|user|benutzer)$/,
  length: /^(seconds ?(viewed|watched)|watch ?duration|duration|(wiedergabe)?dauer|wiedergabedauer)/,
  kind: /^(type|typ|content ?type|material ?type|kind|art)$/,
  title: /^(title|titel|name|movie|film|show|series|serie)/
};
type Column = keyof typeof COLUMNS;

const clean = (h: string) => h.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ').trim().toLowerCase();
const number = (s: string): number | null => (/^\d{1,4}$/.test(s.trim()) ? Number(s) : null);

/** Seconds out of "4000", "01:10:00" or null. */
function seconds(s: string): number | null {
  const parts = s.trim().split(':').map(Number);
  return s.trim() && parts.every(Number.isFinite) ? parts.reduce((a, b) => a * 60 + b, 0) : null;
}

/** "Name - Season 2", "Name: Staffel 2: Folge 3" or "Name, 2. Staffel". */
const IN_SEASON = /^(.+?)\s*([\s:,(–—-])[\s:,(–—-]*(?:(?:season|staffel|saison|temporada|stagione|seizoen|sezon)\s*(\d{1,3})|(\d{1,3})\.\s*staffel)\)?[\s:,–—-]*(.*)$/i;
const NUMBERED = /^(?:episode|folge|ep\.?|episodio|épisode|aflevering)\s*(\d{1,4})\b[\s:.–—-]*(.*)$/i;

function toRow(cell: (c: Column) => string, at: string): FileRow | null {
  const type = cell('kind').toLowerCase();
  if (/trailer|promo|teaser|bonus|live/.test(type)) return null;
  const spent = seconds(cell('length'));
  if (spent !== null && spent < 120) return null;
  let title = cell('title'), episode = cell('episode'), season = number(cell('season')), no = number(cell('number'));
  // A column "Episode" may hold the name.
  if (no === null) episode ||= cell('number');
  const isFilm = /movie|film|feature/.test(type), isShow = /series|serie|episode|folge|tv|show|^full/.test(type);
  const match = isFilm ? null : IN_SEASON.exec(title);
  // "Open Season 2" is a film, unless the file says otherwise.
  const split = match && (isShow || match[2]!.trim()) ? match : null;
  if (split) {
    title = split[1]!;
    season ??= Number(split[3] ?? split[4]);
    episode ||= split[5]!;
  }
  const numbered = NUMBERED.exec(episode);
  if (numbered) {
    no ??= Number(numbered[1]);
    episode = numbered[2]!;
  }
  episode = episode.replace(/^["“„]+|["“”]+$/g, '');
  const kind = isFilm ? 'movie' : isShow || split || season !== null || no !== null || episode ? 'series' : null;
  return title ? { title, episode, season, number: no, kind, at, profile: cell('profile') } : null;
}

function readTable(table: string[][]): FileRow[] {
  const [head = [], ...rows] = table;
  const names = head.map(clean);
  const at = {} as Record<Column, number>;
  for (const c of Object.keys(COLUMNS) as Column[]) at[c] = names.findIndex((h, i) => COLUMNS[c].test(h) && !Object.values(at).includes(i));
  if (at.title < 0 || at.date < 0) throw new Error('Acheron does not find a column with names and one with days in this file.');
  const day = dayReader(rows.map((r) => (r[at.date] ?? '').split(/[ T,]/)[0]!));
  const time = (s: string): string | null => {
    if (/^\d{12,13}$/.test(s)) return isoTime(Number(s));
    if (/^\d{10}$/.test(s)) return isoTime(Number(s) * 1000);
    const named = /[a-z]{3}/i.test(s) ? Date.parse(`${s} UTC`) : NaN;
    return day(s) ?? day(s.split(/[ T,]/)[0]!) ?? (Number.isFinite(named) ? isoTime(named) : null);
  };
  return rows.flatMap((r) => {
    const when = time((r[at.date] ?? '').trim());
    const row = when && toRow((c) => (at[c] < 0 ? '' : (r[at[c]] ?? '').trim()), when);
    return row ? [row] : [];
  });
}

interface TraktTitle {
  title?: string;
  ids?: { imdb?: string | null };
}
interface TraktEntry {
  watched_at?: string;
  last_watched_at?: string;
  movie?: TraktTitle;
  show?: TraktTitle;
  episode?: { season?: number; number?: number };
  seasons?: { number: number; episodes?: { number: number; last_watched_at?: string }[] }[];
}

/** History, watched and watchlist, as the interface of Trakt writes them. */
function readTrakt(list: TraktEntry[]): Seen[] {
  return list.flatMap((e): Seen[] => {
    const at = e.watched_at ?? e.last_watched_at;
    const title = e.movie ?? e.show;
    const base = { id: title?.ids?.imdb ?? null, name: title?.title ?? '' };
    if (e.movie) return [{ ...base, kind: 'movie', at: at ? isoTime(at) : null }];
    if (e.episode) return at ? [{ ...base, kind: 'series', season: e.episode.season, episode: e.episode.number, at: isoTime(at) }] : [];
    if (e.seasons) return e.seasons.flatMap((s) => (s.episodes ?? []).map((x): Seen => ({ ...base, kind: 'series', season: s.number, episode: x.number, at: isoTime(x.last_watched_at ?? at) })));
    return [{ ...base, kind: 'series', at: null }];
  });
}

export function readFile(text: string): Read {
  const src = text.replace(/^\uFEFF/, '').trim();
  if (!/^[[{]/.test(src)) {
    const line = src.split('\n', 1)[0]!;
    const separator = [';', '\t'].find((s) => line.split(s).length > line.split(',').length) ?? ',';
    return { rows: readTable(parseCsv(src, separator)), seen: [] };
  }
  let data: unknown;
  try {
    data = JSON.parse(src);
  } catch {
    throw new Error('This file is damaged.');
  }
  const list = (Array.isArray(data) ? data : Object.values(data as object).flat()).filter((e): e is Record<string, unknown> => typeof e === 'object' && e !== null);
  const isTitle = (v: unknown) => typeof v === 'object' && v !== null;
  const trakt = list.filter((e) => isTitle(e.movie) || isTitle(e.show)) as TraktEntry[];
  if (trakt.length) return { rows: [], seen: readTrakt(trakt) };
  const head = [...new Set(list.flatMap((e) => Object.keys(e)))];
  return { rows: readTable([head, ...list.map((e) => head.map((h) => String(e[h] ?? '')))]), seen: [] };
}

/** Rows grouped into films and series. Where a file does not tell them apart, the names do. */
export function groupRows(rows: FileRow[]): Show[] {
  const out = new Map<string, Show>();
  const plain: Viewing[] = [];
  for (const r of rows.toSorted((a, b) => b.at.localeCompare(a.at))) {
    if (r.kind === null) {
      plain.push({ title: r.title, at: r.at, profile: '' });
      continue;
    }
    const key = `${r.kind} ${r.title}`;
    const show = out.get(key) ?? { kind: r.kind, name: r.title, views: [] };
    show.views.push({ season: r.season, episode: r.episode, number: r.number, at: r.at });
    out.set(key, show);
  }
  for (const show of groupViews(plain)) if (!out.has(`${show.kind} ${show.name}`)) out.set(`${show.kind} ${show.name}`, show);
  return [...out.values()];
}
