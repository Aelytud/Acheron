import assert from 'node:assert/strict';
import { test } from 'node:test';
import { place } from '../src/lib/tiers.ts';
import type { Tier, TierTitle } from '../src/lib/types/tiers.ts';

const title = (id: string, tier: Tier): TierTitle => ({ id, kind: 'movie', name: id, poster: null, tier });
const show = (list: TierTitle[]): string => list.map((t) => t.tier + t.id).join(' ');

test('a title is in one tier only, where it was dropped', () => {
  const list = [title('1', 'S'), title('2', 'S'), title('3', 'A')];
  assert.equal(show(place(list, title('4', 'D'), 'S')), 'S1 S2 A3 S4');
  assert.equal(show(place(list, list[2]!, 'S', '1')), 'S3 S1 S2');
  assert.equal(show(place(list, list[0]!, 'S', '1')), 'S1 S2 A3');
  assert.equal(show(place(list, list[1]!, null)), 'S1 A3');
  assert.equal(show(list), 'S1 S2 A3');
});
