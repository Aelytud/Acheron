import type { HistoryPage, MediaKind, WatchlistEntry } from '$lib/types/media.js';
import type { ImportVideo } from '$lib/import/types.js';
import type { OwnPreferences, Preferences } from '$lib/types/system.js';
import { api, titlePath } from './client.js';

const watchlistPath = (kind: MediaKind, id: string): string => `/watchlist/${kind}/${encodeURIComponent(id)}`;

export const personalApi = {
  watchlist: () => api.get<{ items: WatchlistEntry[] }>('/watchlist').then((r) => r.items),
  addToWatchlist: (kind: MediaKind, id: string) => api.put<WatchlistEntry>(watchlistPath(kind, id)),
  removeFromWatchlist: (kind: MediaKind, id: string) => api.delete(watchlistPath(kind, id)),

  history: (cursor: string | null, limit = 50) => api.get<HistoryPage>('/history', { query: { limit, cursor } }),
  /** Without `videoId` the whole title is forgotten. */
  forget: (titleId: string, videoId?: string) =>
    api.delete(`/history/${encodeURIComponent(titleId)}`, { query: { videoId } }),
  /** Until the title is watched again; history and watched marks stay. */
  hideFromContinue: (titleId: string) => api.delete(`/home/continue/${encodeURIComponent(titleId)}`),
  setWatched: (kind: MediaKind, id: string, videoIds: string[], watched: boolean) =>
    api.put<void>(`${titlePath(kind, id)}/watched`, { videoIds, watched }),
  importTitle: (kind: MediaKind, id: string, body: { watchlist: boolean; videos: ImportVideo[] }) =>
    api.put<{ saved: number; kept: number; unknown: number }>(`${titlePath(kind, id)}/import`, body),
  /** null takes it back. */
  setOpinion: (kind: MediaKind, id: string, liked: boolean | null) =>
    api.put<void>(`${titlePath(kind, id)}/opinion`, { liked }),

  preferences: () => api.get<OwnPreferences>('/preferences'),
  savePreferences: (prefs: Preferences) => api.put<OwnPreferences>('/preferences', prefs)
};
