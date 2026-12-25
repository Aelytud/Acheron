import type { CatalogInfo, CatalogPage, Home, HomeRow, MediaKind, TitlePage, TitleSummary } from '$lib/types/media.js';
import type { StreamList } from '$lib/types/playback.js';
import { api, titlePath } from './client.js';

export const browseApi = {
  home: () => api.get<Home>('/home'),
  /** A recommended row in full. */
  row: (id: string) => api.get<HomeRow>(`/home/rows/${encodeURIComponent(id)}`),
  catalogs: () => api.get<{ items: CatalogInfo[] }>('/catalogs').then((r) => r.items),
  catalog: (id: string, genre: string | null, skip: number) =>
    api.get<CatalogPage>(`/catalogs/${encodeURIComponent(id)}`, { query: { genre, skip: skip || null } }),
  search: (q: string, signal?: AbortSignal) =>
    api.get<{ items: TitleSummary[] }>('/search', { query: { q }, signal }).then((r) => r.items),
  title: (kind: MediaKind, id: string) => api.get<TitlePage>(titlePath(kind, id)),
  related: (kind: MediaKind, id: string) => api.get<{ rows: HomeRow[] }>(`${titlePath(kind, id)}/related`).then((r) => r.rows),
  streams: (kind: MediaKind, id: string, videoId: string) =>
    api.get<StreamList>(`${titlePath(kind, id)}/streams`, { query: { videoId } })
};
