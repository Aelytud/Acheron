import assert from 'node:assert/strict';
import { deflateSync } from 'node:zlib';
import { test } from 'node:test';
import { dayReader, groupViews, matchEpisodes, parseCsv, readActivity } from '../src/lib/import/netflix.ts';
import { fromLibrary, watchedIds } from '../src/lib/import/stremio.ts';

const pack = (on: boolean[]): string => {
  const bytes = new Uint8Array(Math.ceil(on.length / 8));
  on.forEach((v, i) => v && (bytes[i >> 3]! |= 1 << (i & 7)));
  return deflateSync(bytes).toString('base64');
};

test('watched bits belong to the right episodes, also after new ones in front', async () => {
  const ids = Array.from({ length: 11 }, (_, i) => `tt5:1:${i + 1}`);
  const on = ids.map((_, i) => i === 0 || i === 1 || i === 9);
  const field = `tt5:1:10:10:${pack(on)}`;
  assert.deepEqual(await watchedIds(field, ids), ['tt5:1:1', 'tt5:1:2', 'tt5:1:10']);
  assert.deepEqual(await watchedIds(field, ['tt5:0:1', 'tt5:0:2', ...ids]), ['tt5:1:1', 'tt5:1:2', 'tt5:1:10']);
  assert.deepEqual(await watchedIds(field, ids.slice(1)), ['tt5:1:2', 'tt5:1:10']);
  // The example in the source of Stremio.
  assert.equal((await watchedIds('tt2934286:1:5:5:eJyTZwAAAEAAIA==', Array.from({ length: 9 }, (_, i) => `tt2934286:1:${i + 1}`))).at(-1), 'tt2934286:1:5');
  for (const bad of ['', 'x', 'tt5:1:1:1:%%%', 'gone:1:1:AAAA']) assert.deepEqual(await watchedIds(bad, ids), []);
});

test('a Stremio library becomes list, places and watched films', async () => {
  const state = { lastWatched: '2025-05-01T10:00:00Z', timeOffset: 0, duration: 0, timesWatched: 0, flaggedWatched: 0 };
  const got = fromLibrary([
    { _id: 'tt1', name: 'Started', type: 'movie', removed: true, temp: true, state: { ...state, timeOffset: 1_800_000, duration: 7_200_000 } },
    { _id: 'tt2', name: 'Seen', type: 'movie', removed: true, temp: true, state: { ...state, timesWatched: 1 } },
    { _id: 'tt3', name: 'Wanted', type: 'movie', removed: false, temp: false, state },
    { _id: 'tt4', name: 'Looked at', type: 'movie', removed: true, temp: true, state },
    { _id: 'tt5', name: 'Series', type: 'series', removed: false, temp: false, state: { ...state, timeOffset: 600_000, duration: 2_400_000, video_id: 'tt5:1:2', watched: `tt5:1:2:2:${pack([true, true])}` } },
    { _id: 'x', name: 'Channel', type: 'channel', removed: false, temp: false, state }
  ]);
  assert.deepEqual(got.map((f) => f.name), ['Seen', 'Series', 'Started', 'Wanted']);
  const by = (n: string) => got.find((f) => f.name === n)!;
  assert.deepEqual(by('Started').videos, [{ videoId: 'tt1', positionSecs: 1800, durationSecs: 7200, at: '2025-05-01T10:00:00.000Z' }]);
  assert.equal(by('Started').inList, false);
  assert.equal(by('Seen').videos[0]?.watched, true);
  assert.deepEqual([by('Wanted').inList, by('Wanted').videos.length], [true, 0]);
  const late = await by('Series').late!([{ videoId: 'tt5:1:2', season: 1, episode: 2, releasedAt: null }, { videoId: 'tt5:1:1', season: 1, episode: 1, releasedAt: null }]);
  // The episode in progress stays in progress, and is the newest.
  assert.deepEqual(late.map((v) => v.videoId), ['tt5:1:1']);
  assert.ok(late[0]!.at < by('Series').videos[0]!.at);
});

test('csv with quotes, commas and line breaks', () => {
  assert.deepEqual(parseCsv('\uFEFFTitle,Date\r\n"A ""b"", c",1/2/24\n"x\ny",3\n\n'), [['Title', 'Date'], ['A "b", c', '1/2/24'], ['x\ny', '3']]);
});

test('days are read as the account writes them', () => {
  assert.equal(dayReader(['12/24/25'])('1/2/25'), '2025-01-02T12:00:00.000Z');
  assert.equal(dayReader(['24/12/25'])('1/2/25'), '2025-02-01T12:00:00.000Z');
  assert.equal(dayReader(['01.02.25'])('01.02.25'), '2025-02-01T12:00:00.000Z');
  assert.equal(dayReader([])('2025-02-01 20:15:03'), '2025-02-01T20:15:03.000Z');
  assert.equal(dayReader([])('soon'), null);
});

const SHORT = `Title,Date
"Dark: Staffel 1: Doppelleben",3/14/25
"Dark: Staffel 1: Lügen",3/13/25
"Dark: Staffel 1: Geheimnisse",3/12/25
"Kill Bill: Volume 1",2/1/25
"The Irishman",1/30/25
"Stranger Things: Season 2: Chapter One: MADMAX",1/2/25`;

test('films and series are told apart', () => {
  const shows = groupViews(readActivity(SHORT));
  assert.deepEqual(shows.map((s) => [s.kind, s.name, s.views.length]), [['series', 'Dark', 3], ['movie', 'Kill Bill: Volume 1', 1], ['movie', 'The Irishman', 1], ['series', 'Stranger Things', 1]]);
  assert.deepEqual(shows[3]!.views[0], { season: 2, episode: 'Chapter One: MADMAX', at: '2025-01-02T12:00:00.000Z' });
});

test('the long list leaves out trailers and short looks', () => {
  const long = 'Profile Name,Start Time,Duration,Attributes,Title,Supplemental Video Type\nAnna,2025-01-01 20:00:00,01:40:00,,Film,\nAnna,2025-01-01 19:00:00,00:01:10,,Short,\nBen,2025-01-01 19:00:00,00:40:00,,Clip,TRAILER';
  assert.deepEqual(readActivity(long).map((v) => [v.profile, v.title]), [['Anna', 'Film']]);
  assert.throws(() => readActivity('a,b,c\n1,2,3'));
  assert.throws(() => readActivity('Title,Date\n'));
});

test('episodes by name, by number, then in order', () => {
  const eps = ['Secrets', 'Lies', 'Past and Present', 'Double Lives'].map((name, i) => ({ videoId: `d:1:${i + 1}`, season: 1, episode: i + 1, name }));
  const dark = groupViews(readActivity(SHORT))[0]!;
  const got = matchEpisodes(dark.views, eps);
  assert.deepEqual(got.videos.map((v) => [v.videoId, v.at.slice(0, 10)]), [['d:1:1', '2025-03-12'], ['d:1:2', '2025-03-13'], ['d:1:3', '2025-03-14']]);
  assert.deepEqual([got.counted, got.missing], [3, 0]);
  const at = '2025-01-01T12:00:00.000Z';
  const named = matchEpisodes([{ season: 1, episode: 'lies', at }, { season: 1, episode: 'Folge 4', at }, { season: 7, episode: 'What', at }], eps);
  assert.deepEqual(named.videos.map((v) => v.videoId).sort(), ['d:1:2', 'd:1:4']);
  assert.deepEqual([named.counted, named.missing], [0, 1]);
});
