import type { OpenPlayback, PlaybackProgress, PlaybackSession } from '$lib/types/playback.js';
import { creatingApi, partingApi, textApi } from './client.js';

export const playbackApi = {
  open: (request: OpenPlayback, signal?: AbortSignal) => creatingApi.post<PlaybackSession>('/playback', request, { signal }),
  /** Sent with keepalive: also arrives when the page is being closed. */
  close: (id: string) => partingApi.delete(`/playback/${id}`),
  progress: (id: string, progress: PlaybackProgress) =>
    partingApi.post<void>(`/playback/${id}/progress`, progress),
  subtitles: (id: string, track: number, signal?: AbortSignal) =>
    textApi.get<string>(`/playback/${id}/subtitles/${track}`, { signal })
};
