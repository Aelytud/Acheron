/*
 * Services that know which title and which episode it was. What carries an IMDb id is taken over as
 * it is; the rest has to be found by name, as for Netflix.
 */
import type { MediaKind } from '$lib/types/media.js';
import type { Show } from './netflix.js';
import type { Found, ImportVideo } from './types.js';

export interface Seen {
  kind: MediaKind;
  /** Id of the film or series there, or null. */
  id: string | null;
  name: string;
  poster?: string | null;
  season?: number | null;
  episode?: number | null;
  /** ISO time; null when it is only in the list. */
  at: string | null;
  /** Where it was left; without it the video was watched to the end. */
  positionSecs?: number;
  durationSecs?: number;
  /** The whole series was marked as watched. */
  isWhole?: boolean;
}

/** Milliseconds, or digits such as 20250131201500. */
export function isoTime(value: number | string | null | undefined): string {
  let ms = typeof value === 'number' ? value : Date.parse(value ?? '');
  const d = /^(\d{4})(\d\d)(\d\d)(\d\d)(\d\d)(\d\d)$/.exec(String(value));
  if (d) ms = Date.UTC(+d[1]!, +d[2]! - 1, +d[3]!, +d[4]!, +d[5]!, +d[6]!);
  return new Date(Number.isFinite(ms) && Math.abs(ms) < 8.64e15 ? ms : 0).toISOString();
}

/** Every episode that was out on that day. */
export function wholeSeries(at: string, videos: ImportVideo[]): NonNullable<Found['late']> {
  const known = new Set(videos.map((v) => v.videoId));
  return async (episodes) => episodes.filter((e) => e.season > 0 && !known.has(e.videoId) && e.releasedAt !== null && Date.parse(e.releasedAt) <= Date.parse(at)).map((e) => ({ videoId: e.videoId, watched: true, at }));
}

export function collect(list: Seen[]): { found: Found[]; shows: Show[] } {
  const titles = new Map<string, Seen[]>();
  for (const s of list) {
    const key = `${s.kind} ${s.id ?? s.name}`;
    if (s.id || s.name) titles.set(key, [...(titles.get(key) ?? []), s]);
  }
  const found: Found[] = [], shows: Show[] = [];
  for (const all of titles.values()) {
    const { kind, id } = all[0]!;
    const name = all.find((s) => s.name)?.name ?? id!;
    const inList = all.some((s) => s.at === null);
    const seen = all.filter((s) => s.at !== null && (kind === 'movie' || s.isWhole || (s.season != null && s.episode != null)));
    if (!inList && !seen.length) continue;
    const isOpen = (s: Seen) => s.positionSecs !== undefined && s.durationSecs !== undefined && s.positionSecs < s.durationSecs * 0.9;
    if (!id || !/^tt\d+$/.test(id)) {
      // Only what was watched to the end can be told by name.
      const whole = seen.find((s) => s.isWhole)?.at ?? undefined;
      const views = seen.filter((s) => !isOpen(s) && !s.isWhole).map((s) => ({ season: s.season ?? null, episode: '', number: s.episode ?? null, at: s.at! }));
      if (views.length || inList || whole) shows.push({ kind, name, inList, whole, views: views.sort((a, b) => b.at.localeCompare(a.at)) });
      continue;
    }
    const videos: ImportVideo[] = seen
      .filter((s) => !s.isWhole)
      .map((s) => ({
        videoId: kind === 'movie' ? id : `${id}:${s.season}:${s.episode}`,
        at: s.at!,
        ...(isOpen(s) ? { positionSecs: s.positionSecs, durationSecs: s.durationSecs } : { watched: true, durationSecs: s.durationSecs ?? 0 })
      }));
    const whole = seen.find((s) => s.isWhole);
    const count = new Set(videos.map((v) => v.videoId)).size;
    const open = kind === 'movie' ? seen.find(isOpen) : undefined;
    found.push({
      kind,
      id,
      name,
      poster: all.find((s) => s.poster)?.poster ?? null,
      inList,
      videos,
      late: whole ? wholeSeries(whole.at!, videos) : undefined,
      note: whole ? 'All episodes' : kind === 'series' && count ? `${count} ${count === 1 ? 'episode' : 'episodes'}` : open && !seen.some((s) => !isOpen(s)) ? `${Math.max(1, Math.round((open.positionSecs! / open.durationSecs!) * 100))} % watched` : count ? 'Watched' : 'In the library'
    });
  }
  return { found: found.sort((a, b) => a.name.localeCompare(b.name)), shows };
}
