import type { FileMatch, ImageSlot, LibraryFile, LibraryFilter, LibraryTitle, ScanStatus, SharedFolder, TitleEdit } from '$lib/types/library.js';
import type { MediaKind } from '$lib/types/media.js';
import { api, sendFile, titlePath } from './client.js';

const ownPath = (kind: MediaKind, id: string): string => `/library${titlePath(kind, id)}`;
const imagePath = (kind: MediaKind, id: string, slot: ImageSlot): string => `${ownPath(kind, id)}/images/${slot}`;

export const libraryApi = {
  files: (state: LibraryFilter) =>
    api.get<{ items: LibraryFile[] }>('/library/files', { query: { state } }).then((r) => r.items),
  match: (id: string, match: FileMatch) => api.put<LibraryFile>(`/library/files/${id}/match`, match),
  folders: () => api.get<{ items: SharedFolder[] }>('/library/folders').then((r) => r.items),
  shareFolder: (folder: string, groups: string[]) => api.put<void>('/library/folders', { folder, groups }),
  scanStatus: () => api.get<ScanStatus>('/library/scan'),
  startScan: () => api.post<void>('/library/scan'),

  title: (kind: MediaKind, id: string) => api.get<LibraryTitle>(ownPath(kind, id)),
  saveTitle: (kind: MediaKind, id: string, edit: TitleEdit) => api.put<void>(ownPath(kind, id), edit),
  uploadImage: (kind: MediaKind, id: string, slot: ImageSlot, picture: Blob) => sendFile(imagePath(kind, id, slot), picture),
  takeFrame: (kind: MediaKind, id: string, slot: ImageSlot, fileId: string, atSecs: number) =>
    api.post<void>(`${imagePath(kind, id, slot)}/frame`, { fileId, atSecs }),
  resetImage: (kind: MediaKind, id: string, slot: ImageSlot) => api.delete(imagePath(kind, id, slot)),
  /** Address of a picture of the video, for `<img>`. */
  frameUrl: (fileId: string, slot: ImageSlot, atSecs: number): string =>
    `/api/v1/library/files/${fileId}/frame?slot=${slot}&at=${atSecs.toFixed(1)}`
};
