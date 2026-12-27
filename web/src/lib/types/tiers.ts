import type { MediaKind, Progress } from './media.js';

export interface SeenTitle {
  /** The entry played last. */
  latest: Progress;
  /** Videos watched to the end. */
  watched: number;
}

export type Tier = 'S' | 'A' | 'B' | 'C' | 'D';

export interface TierTitle {
  id: string;
  kind: MediaKind;
  name: string;
  poster: string | null;
  tier: Tier;
}

export interface Tiers {
  titles: TierTitle[];
  /** Id of the link, while the list is shared. */
  share: string | null;
}
