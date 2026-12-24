import type { MediaKind } from './types/media.js';

export const titleHref = (kind: MediaKind, id: string): string => `/title/${kind}/${encodeURIComponent(id)}`;

/** Rows the server makes up for the person; `GET /home/rows/{id}` has them in full. */
export const isRecommended = (rowId: string): boolean => rowId === 'picks' || /^(because|theme|with|director):/.test(rowId);
export const rowHref = (rowId: string): string => `/more/${encodeURIComponent(rowId)}`;

/** Without `videoId` the player continues where the person left off. */
export function watchHref(kind: MediaKind, id: string, videoId?: string | null, streamId?: string | null): string {
  const query = new URLSearchParams();
  if (videoId) query.set('video', videoId);
  if (streamId) query.set('stream', streamId);
  const qs = query.toString();
  return `/watch/${kind}/${encodeURIComponent(id)}${qs ? `?${qs}` : ''}`;
}

export const kindParam = (value: string | undefined): MediaKind => (value === 'series' ? 'series' : 'movie');
