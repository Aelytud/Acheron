import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bitrate, Traffic } from '../src/lib/player/traffic.ts';

test('speed counts only the time of loading, over the last parts', () => {
  const t = new Traffic();
  assert.deepEqual([t.speed, t.rate, t.waitMs], [null, null, null]);
  t.add({ bytes: 1_000_000, secs: 4, asked: 0, first: 900, end: 1000 });
  assert.equal(t.speed, 80_000_000);
  assert.equal(t.rate, 2_000_000);
  assert.equal(t.waitMs, 900);
  for (let i = 0; i < 5; i++) t.add({ bytes: 1_000_000, secs: 4, asked: 0, first: 0, end: 1000 });
  assert.equal(t.speed, 8_000_000);
  assert.equal(t.bytes, 6_000_000);
});

test('a part out of the cache takes no time', () => {
  const t = new Traffic();
  t.add({ bytes: 10, secs: 4, asked: 5, first: 5, end: 5 });
  assert.equal(t.speed, null);
});

test('bit rates', () => {
  assert.deepEqual([bitrate(384_000), bitrate(8_420_000), bitrate(250_400_000)], ['384 kbit/s', '8.4 Mbit/s', '250 Mbit/s']);
});
