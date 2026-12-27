import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { gzipSync } from 'node:zlib';
import { bookmark, readCollected } from '../src/lib/import/anisites.ts';
import { unpack } from '../src/lib/import/handover.ts';

const NOW = Date.UTC(2026, 0, 1, 12);

test('what the bookmark saves becomes series, films and list', () => {
  const shows = readCollected(
    JSON.stringify({
      acheron: 1,
      shows: [
        { name: 'Link Click', imdb: 'tt14976292', inList: true, views: [{ season: 1, episode: 1, name: 'Emma', at: '2025-05-01T10:00:00.000Z' }, { season: 2, episode: 3, name: '', at: '2025-06-01T10:00:00.000Z' }, { season: 0, episode: 1, name: 'The Film', at: null }] },
        { name: 'Wanted', imdb: 'nonsense', inList: true, views: [] }
      ]
    }),
    NOW
  );
  assert.deepEqual(shows.map((s) => [s.kind, s.name, s.id, s.inList, s.views.map((v) => [v.season, v.number, v.at])]), [
    ['series', 'Link Click', 'tt14976292', true, [[2, 3, '2025-06-01T10:00:00.000Z'], [1, 1, '2025-05-01T10:00:00.000Z']]],
    ['movie', 'The Film', undefined, undefined, [[null, undefined, '2026-01-01T11:59:00.000Z']]],
    ['series', 'Wanted', undefined, true, []]
  ]);
  for (const bad of ['', '[]', '{"shows":[]}']) assert.throws(() => readCollected(bad), /not what the bookmark/);
});

test('the bookmark is valid code', () => {
  const code = readFileSync(new URL('../src/lib/import/anisites.collect.js', import.meta.url), 'utf8');
  const link = bookmark(code, 'https://acheron.test');
  assert.ok(!/\s/.test(link));
  new Function(decodeURIComponent(link.slice('javascript:'.length)));
});

test('what the bookmark sends in the address is unpacked', async () => {
  const text = JSON.stringify({ acheron: 1, shows: [{ name: 'Größe ✓ 進撃', views: [] }] });
  assert.equal(await unpack(gzipSync(text).toString('base64url')), text);
  await assert.rejects(unpack('bm90IGd6aXA'));
  await assert.rejects(unpack(gzipSync(Buffer.alloc(40 * 1024 * 1024)).toString('base64url')), /too long/);
});
