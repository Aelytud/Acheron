import type { MediaKind } from '$lib/types/media.js';

export interface ImportVideo {
  videoId: string;
  positionSecs?: number;
  durationSecs?: number;
  watched?: boolean;
  /** ISO time. */
  at: string;
}

/** One title as it goes to the server. */
export interface Found {
  kind: MediaKind;
  id: string;
  name: string;
  poster: string | null;
  inList: boolean;
  videos: ImportVideo[];
  /** Watched episodes of a series are known only together with its episodes. */
  late?: (episodes: { videoId: string; season: number; episode: number; releasedAt: string | null }[]) => Promise<ImportVideo[]>;
  /** What to say about it in the list. */
  note: string;
}
