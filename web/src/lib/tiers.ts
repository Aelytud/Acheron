import type { Tier, TierTitle } from './types/tiers.ts';

export const TIERS: { tier: Tier; word: string }[] = [
  { tier: 'S', word: 'Best of all' },
  { tier: 'A', word: 'Great' },
  { tier: 'B', word: 'Good' },
  { tier: 'C', word: 'Okay' },
  { tier: 'D', word: 'Bad' }
];

/** The list with `title` in `tier`, in front of `before` or at the end; without a tier it is taken out. */
export function place(list: TierTitle[], title: Omit<TierTitle, 'tier'>, tier: Tier | null, before?: string): TierTitle[] {
  if (before === title.id) return list;
  const rest = list.filter((t) => t.id !== title.id);
  if (!tier) return rest;
  const { id, kind, name, poster } = title;
  const at = before ? rest.findIndex((t) => t.id === before) : -1;
  return rest.toSpliced(at < 0 ? rest.length : at, 0, { id, kind, name, poster, tier });
}
