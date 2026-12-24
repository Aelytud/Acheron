import type { FileMatch, LibraryFile, LibraryFilter, ScanStatus } from '$lib/types/library.js';
import { api } from './client.js';

export const libraryApi = {
  files: (state: LibraryFilter) =>
    api.get<{ items: LibraryFile[] }>('/library/files', { query: { state } }).then((r) => r.items),
  match: (id: string, match: FileMatch) => api.put<LibraryFile>(`/library/files/${id}/match`, match),
  scanStatus: () => api.get<ScanStatus>('/library/scan'),
  startScan: () => api.post<void>('/library/scan')
};
