/*
 * The library of a Stremio account. The person confirms the sign-in on Stremio's own page, as for
 * a television; no password passes through here, and the key is forgotten with the page. Fields
 * as in github.com/Stremio/stremio-core.
 */
import type { Found, ImportVideo } from './types.js';

const LINK = 'https://link.stremio.com/api/v2';
const API = 'https://api.strem.io/api';

interface State {
  lastWatched?: string | null;
  timeOffset?: number;
  duration?: number;
  timesWatched?: number;
  flaggedWatched?: number;
  video_id?: string | null;
  watched?: string | null;
}
export interface LibraryItem {
  _id: string;
  name: string;
  type: string;
  poster?: string | null;
  removed?: boolean;
  temp?: boolean;
  _mtime?: string;
  state?: State | null;
}
export interface LinkCode {
  code: string;
  link: string;
}

async function ask<T>(url: string, init?: RequestInit): Promise<T> {
  let answer: { result?: T; error?: { message?: string } };
  try {
    const res = await fetch(url, { ...init, credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(30_000) });
    answer = await res.json();
  } catch {
    throw new Error('Stremio does not answer.');
  }
  if (answer.result === undefined || answer.result === null) throw new Error(answer.error?.message ? `Stremio says: ${answer.error.message}` : 'Stremio sent no answer.');
  return answer.result;
}

export const createLink = async (): Promise<LinkCode> => {
  const { code, link } = await ask<LinkCode>(`${LINK}/create?type=Create`);
  // It becomes a link on the page.
  if (!code || new URL(link).origin !== 'https://link.stremio.com') throw new Error('Stremio sent no answer.');
  return { code, link };
};
/** The key once the person has confirmed; null until then. */
export const readLink = async (code: string): Promise<string | null> => {
  try {
    return (await ask<{ authKey?: string }>(`${LINK}/read?type=Read&code=${encodeURIComponent(code)}`)).authKey ?? null;
  } catch {
    return null;
  }
};
export const readLibrary = (authKey: string): Promise<LibraryItem[]> =>
  ask<LibraryItem[]>(`${API}/datastoreGet`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ type: 'DatastoreGet', authKey, collection: 'libraryItem', ids: [], all: true })
  });

const iso = (...times: (string | null | undefined)[]): string => {
  for (const t of times) if (t && Number.isFinite(Date.parse(t))) return new Date(t).toISOString();
  return new Date(0).toISOString();
};
const secs = (ms: number | undefined): number => (ms && ms > 0 && Number.isFinite(ms) ? Math.round(ms) / 1000 : 0);

/**
 * `{last watched video}:{its place, from 1}:{packed bits}`, one bit per episode in order. Episodes
 * added in front since then move the bits, so they are counted from the named video.
 */
export async function watchedIds(field: string, ids: string[]): Promise<string[]> {
  const parts = field.split(':');
  const packed = parts.pop(), place = Number(parts.pop());
  const at = ids.indexOf(parts.join(':'));
  if (!packed || !Number.isInteger(place) || at < 0) return [];
  let bits: Uint8Array;
  try {
    const raw = Uint8Array.from(atob(packed), (c) => c.charCodeAt(0));
    bits = new Uint8Array(await new Response(new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate'))).arrayBuffer());
  } catch {
    return [];
  }
  const shift = place - at - 1;
  return ids.filter((_, i) => i + shift >= 0 && ((bits[(i + shift) >> 3] ?? 0) >> ((i + shift) & 7)) & 1);
}

export function fromLibrary(items: LibraryItem[]): Found[] {
  const out: Found[] = [];
  for (const it of items) {
    if ((it.type !== 'movie' && it.type !== 'series') || !it._id || !it.name) continue;
    const s = it.state ?? {};
    const at = iso(s.lastWatched, it._mtime);
    const kind = it.type;
    const inList = !it.removed && !it.temp;
    const positionSecs = secs(s.timeOffset), durationSecs = secs(s.duration);
    // Stremio points at the next episode with an offset of a millisecond.
    const isStarted = positionSecs >= 60 && durationSecs > 0 && (!it.removed || it.temp === true);
    const isSeen = kind === 'movie' && ((s.timesWatched ?? 0) > 0 || (s.flaggedWatched ?? 0) > 0);
    const videos: ImportVideo[] = [];
    const videoId = kind === 'movie' ? it._id : s.video_id;
    if (isStarted && videoId) videos.push({ videoId, positionSecs, durationSecs, at });
    else if (isSeen) videos.push({ videoId: it._id, watched: true, durationSecs, at });
    const field = kind === 'series' ? s.watched : null;
    if (!inList && !videos.length && !field) continue;
    out.push({
      kind,
      id: it._id,
      name: it.name,
      poster: it.poster?.startsWith('https://') ? it.poster : null,
      inList,
      videos,
      late: field
        ? async (episodes) => {
            const sorted = episodes.toSorted((a, b) => a.season - b.season || a.episode - b.episode || Date.parse(a.releasedAt ?? '') - Date.parse(b.releasedAt ?? '') || 0);
            // A little earlier than the episode in progress, which was opened last.
            const before = new Date(Math.max(0, Date.parse(at) - 1000)).toISOString();
            return (await watchedIds(field, sorted.map((e) => e.videoId))).filter((id) => !isStarted || id !== videoId).map((id) => ({ videoId: id, watched: true, at: before }));
          }
        : undefined,
      note: isStarted ? `${Math.min(99, Math.max(1, Math.round((positionSecs / durationSecs) * 100)))} % watched` : isSeen ? 'Watched' : field ? 'Watched episodes' : 'In the library'
    });
  }
  return out.sort((a, b) => a.name.localeCompare(b.name));
}
