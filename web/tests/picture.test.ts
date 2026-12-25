import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cover, focusOf, widePicture } from '../src/lib/picture.ts';

test('a wide picture loses its sides for a poster', () => {
  assert.deepEqual(cover(3000, 1200, [800, 1200]), { x: 1100, y: 0, width: 800, height: 1200 });
});

test('a tall picture loses top and bottom for a background', () => {
  assert.deepEqual(cover(1600, 1800, [1920, 1080]), { x: 0, y: 450, width: 1600, height: 900 });
});

test('the place to look at is read from the address', () => {
  assert.equal(focusOf('/api/v1/titles/movie/x/images/poster?v=12&focus=60-20'), '60% 20%');
  assert.equal(focusOf('/api/v1/titles/movie/x/images/poster?v=12'), null);
  assert.equal(focusOf(null), null);
});

test('only backgrounds of metahub have a larger version', () => {
  assert.equal(widePicture('https://images.metahub.space/background/medium/tt1/img'), 'https://images.metahub.space/background/large/tt1/img');
  assert.equal(widePicture('https://img.test/background/medium/a.jpg'), 'https://img.test/background/medium/a.jpg');
});
