import type { SeenTitle, Tiers, TierTitle } from '$lib/types/tiers.js';
import { api } from './client.js';

export const tiersApi = {
  seen: () => api.get<{ items: SeenTitle[] }>('/seen').then((r) => r.items),
  get: () => api.get<Tiers>('/tiers'),
  save: (titles: TierTitle[]) => api.put<void>('/tiers', { titles: titles.map(({ id, tier }) => ({ id, tier })) }),
  share: () => api.put<Tiers>('/tiers/share'),
  unshare: () => api.delete('/tiers/share'),
  shared: (id: string) => api.get<{ name: string; titles: TierTitle[] }>(`/shared-tiers/${encodeURIComponent(id)}`)
};
