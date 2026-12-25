import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileFacts, runtimeText } from '../src/lib/format.ts';
import { watchHref } from '../src/lib/links.ts';

test('running times read the same whatever the catalog writes', () => {
  assert.equal(runtimeText('173 min'), '2 h 53 min');
  assert.equal(runtimeText('45'), '45 min');
  assert.equal(runtimeText('2h 10min'), '2h 10min');
  assert.equal(runtimeText(null), null);
});

test('the facts of a file leave out what is not known', () => {
  const file = { durationSecs: 5400, resolution: '1080p', videoCodec: 'h264', audioLanguages: ['ger'], sizeBytes: 3 * 1024 ** 3 };
  assert.deepEqual(fileFacts(file), ['1 h 30 min', '1080p', 'H.264', 'German', '3.0 GB']);
  assert.deepEqual(fileFacts({ ...file, durationSecs: null, resolution: null, videoCodec: null, audioLanguages: [] }), ['3.0 GB']);
});

test('playing can start at a scene', () => {
  assert.equal(watchHref('movie', 'local:1', null, null, 95.4), '/watch/movie/local%3A1?at=95.4');
});
