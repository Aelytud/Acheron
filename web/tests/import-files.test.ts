import assert from 'node:assert/strict';
import { test } from 'node:test';
import { collect } from '../src/lib/import/collect.ts';
import { groupRows, readFile } from '../src/lib/import/file.ts';
import { matchEpisodes } from '../src/lib/import/netflix.ts';
import { toSeen } from '../src/lib/import/nuvio.ts';

const T = Date.UTC(2025, 4, 1, 10);
const AT = '2025-05-01T10:00:00.000Z';
const brief = (text: string) => groupRows(readFile(text).rows).map((s) => [s.kind, s.name, s.views.map((v) => `${v.season}/${v.number ?? null}/${v.episode}`)]);

test('a Nuvio account becomes list, places and watched episodes', async () => {
  const { found, shows } = collect(
    toSeen(
      [
        { content_id: 'tt1', content_type: 'movie', title: 'Seen', watched_at: T },
        { content_id: 'tt2', content_type: 'series', title: 'Series', season: 1, episode: 1, watched_at: 20250501100000 },
        { content_id: 'tt3', content_type: 'series', title: 'Whole', watched_at: T },
        { content_id: 'tmdb:9', content_type: 'movie', title: 'Without id', watched_at: T },
        { content_id: 'x', content_type: 'channel', title: 'Channel', watched_at: T }
      ],
      [
        { content_id: 'tt2', content_type: 'series', season: 1, episode: 2, position: 600_000, duration: 2_400_000, last_watched: T },
        { content_id: 'tt5', content_type: 'movie', position: 5000, duration: 7_200_000, last_watched: T }
      ],
      [
        { content_id: 'tt4', content_type: 'movie', name: 'Wanted', poster: 'https://x/p.jpg' },
        { content_id: 'tmdb:8', content_type: 'movie', name: 'Wanted without id' }
      ]
    )
  );
  assert.deepEqual(found.map((f) => [f.id, f.inList, f.note]), [['tt1', false, 'Watched'], ['tt2', false, '2 episodes'], ['tt4', true, 'In the library'], ['tt3', false, 'All episodes']]);
  assert.deepEqual(found[1]!.videos, [
    { videoId: 'tt2:1:1', at: AT, watched: true, durationSecs: 0 },
    { videoId: 'tt2:1:2', at: AT, positionSecs: 600, durationSecs: 2400 }
  ]);
  const late = await found[3]!.late!([
    { videoId: 'tt3:1:1', season: 1, episode: 1, releasedAt: '2020-01-01T00:00:00Z' },
    { videoId: 'tt3:1:2', season: 1, episode: 2, releasedAt: '2026-01-01T00:00:00Z' },
    { videoId: 'tt3:0:1', season: 0, episode: 1, releasedAt: '2020-01-01T00:00:00Z' }
  ]);
  assert.deepEqual(late.map((v) => v.videoId), ['tt3:1:1']);
  assert.deepEqual(shows.map((s) => [s.name, s.inList, s.views.length]), [['Wanted without id', true, 0], ['Without id', false, 1]]);
});

test('the lists of the Prime Video exporter, as table and as JSON', () => {
  const want = [['series', 'The Terminal List: Dark Wolf', ['1/1/INHERENT RESOLVE']], ['movie', 'Everything Everywhere All at Once', ['null/null/']]];
  assert.deepEqual(brief(`"Date Watched","Type","Title","Episode Title","Global Title Identifier"
"2025-09-28 02:00:24.173","Series","The Terminal List: Dark Wolf - Season 1","Episode 1: ""INHERENT RESOLVE""","amzn1"
"2023-10-03 04:06:31.437","Movie","Everything Everywhere All at Once","","amzn1"`), want);
  const json = JSON.stringify([
    { dateWatched: 1759024824173, type: 'Series', title: 'The Terminal List: Dark Wolf - Season 1', episodeTitle: 'Episode 1: "INHERENT RESOLVE"' },
    { dateWatched: 1696305991437, type: 'Movie', title: 'Everything Everywhere All at Once', episodeTitle: '' }
  ]);
  assert.deepEqual(brief(json), want);
  assert.equal(readFile(json).rows[0]!.at, '2025-09-28T02:00:24.173Z');
});

test('the data of Amazon: no trailers, nothing that ran for a moment, German names', () => {
  assert.deepEqual(brief(`Playback Start Datetime (UTC);Title;Material Type;Seconds Viewed;Profile Name
2024-04-01 20:00:00;Das Boot;Feature;4000;A
2024-04-01 21:00:00;Das Boot;Trailer;400;A
2024-04-02 20:00:00;The Boys: Staffel 1: Folge 3;Full;3000;A
2024-04-03 20:00:00;Reacher Staffel 2;Full;20;A`), [['series', 'The Boys', ['1/3/']], ['movie', 'Das Boot', ['null/null/']]]);
});

test('an own list', () => {
  const rows = brief('Title,Date,Season,Episode\nDark,2025-03-14,1,2\nInception,2025-03-20,,\nOpen Season 2,"March 3, 2025",,\n');
  assert.deepEqual(rows, [['series', 'Dark', ['1/2/']], ['movie', 'Inception', ['null/null/']], ['movie', 'Open Season 2', ['null/null/']]]);
  const [dark] = groupRows(readFile('Title,Date,Season,Episode\nDark,2025-03-14,1,2').rows);
  const all = [1, 2, 3].map((n) => ({ videoId: `tt:1:${n}`, season: 1, episode: n, name: `Name ${n}` }));
  assert.deepEqual(matchEpisodes(dark!.views, all).videos.map((v) => v.videoId), ['tt:1:2']);
  assert.throws(() => readFile('a,b\n1,2'), /does not find a column/);
  assert.throws(() => readFile('{'), /damaged/);
});

test('history, watched and watchlist of Trakt', () => {
  const show = { title: 'Dark', ids: { imdb: 'tt5753856' } };
  const { found } = collect(readFile(JSON.stringify([
    { watched_at: AT, type: 'episode', episode: { season: 1, number: 2 }, show },
    { last_watched_at: AT, show, seasons: [{ number: 1, episodes: [{ number: 1, last_watched_at: AT }] }] },
    { watched_at: AT, type: 'movie', movie: { title: 'Inception', ids: { imdb: 'tt1375666' } } },
    { listed_at: AT, type: 'movie', movie: { title: 'Wanted', ids: { imdb: 'tt1' } } }
  ])).seen);
  assert.deepEqual(found.map((f) => [f.name, f.inList, f.videos.map((v) => v.videoId)]), [['Dark', false, ['tt5753856:1:2', 'tt5753856:1:1']], ['Inception', false, ['tt1375666']], ['Wanted', true, []]]);
});
