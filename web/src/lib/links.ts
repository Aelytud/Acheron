import type { MediaKind } from './types/media.js';

export const titleHref = (kind: MediaKind, id: string): string => `/title/${kind}/${encodeURIComponent(id)}`;

/** Rows the server makes up for the person; `GET /home/rows/{id}` has them in full. */
export const isRecommended = (rowId: string): boolean => rowId === 'picks' || /^(because|theme|with|director|like):/.test(rowId);
export const rowHref = (rowId: string): string => `/more/${encodeURIComponent(rowId)}`;

/** Without `videoId` the player continues where the person left off. */
export function watchHref(kind: MediaKind, id: string, videoId?: string | null, streamId?: string | null, atSecs?: number | null): string {
  const query = new URLSearchParams();
  if (videoId) query.set('video', videoId);
  if (streamId) query.set('stream', streamId);
  if (atSecs != null) query.set('at', String(atSecs));
  const qs = query.toString();
  return `/watch/${kind}/${encodeURIComponent(id)}${qs ? `?${qs}` : ''}`;
}

/** Search finds the films of a person by the name. */
export const personHref = (name: string): string => `/search?q=${encodeURIComponent(name)}`;
export const genreHref = (kind: MediaKind, genre: string): string => `/${kind === 'series' ? 'series' : 'movies'}?genre=${encodeURIComponent(genre)}`;

export const kindParam = (value: string | undefined): MediaKind => (value === 'series' ? 'series' : 'movie');
