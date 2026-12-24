import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cover } from '../src/lib/picture.ts';

test('a wide picture loses its sides for a poster', () => {
  assert.deepEqual(cover(3000, 1200, [800, 1200]), { x: 1100, y: 0, width: 800, height: 1200 });
});

test('a tall picture loses top and bottom for a background', () => {
  assert.deepEqual(cover(1600, 1800, [1920, 1080]), { x: 0, y: 450, width: 1600, height: 900 });
});
