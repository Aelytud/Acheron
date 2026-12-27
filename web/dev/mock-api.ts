/*
 * Fake Acheron API for UI work without a server: `npm run dev:mock`. Titles are real (a snapshot of
 * the Cinemeta catalogs in mock-data.json), pictures load from metahub.space at runtime.
 *
 * Try the other states with `?mock=` once, it is kept until the next one: `slow`, `error`, `empty`,
 * `viewer` (no library, no admin pages), `folder` (only a
 * shared folder), `none` (back to normal). In the source list, "Broken" cannot
 * be played. "Summer holiday 2019" is an own video with scenes, "Garden in may" one of which only
 * the file is known.
 */
import type { Plugin } from 'vite';
import data from './mock-data.json';
import { DAY, HOUR, MIN, MockError, MockRouter, authRoutes, devUser, iso, mockPlugin } from './mock-kit';
import { CLIP_SECS, offsetOf, openSession, prepareClip, serveMedia, sessions } from './mock-media';

type Kind = 'movie' | 'series';
type Row = (typeof data.movies)[number];

const art = (type: string, id: string): string => `https://images.metahub.space/${type}/medium/${id}/img`;
const summary = (row: Row, kind: Kind) => ({
  id: row.id,
  kind,
  name: row.name,
  poster: art('poster', row.id),
  background: art('background', row.id),
  logo: art('logo', row.id),
  description: row.description,
  year: row.year?.replace('\u2013', '-') ?? null,
  rating: row.rating,
  genres: row.genres
});
const TITLES: Record<Kind, ReturnType<typeof summary>[]> = {
  movie: data.movies.map((m) => summary(m, 'movie')),
  series: data.series.map((s) => summary(s, 'series'))
};
const OWN = (n: string): string => `local:5f0c5f7e-6c5e-4c55-9d1c-0a4f2f1f7a${n}`;
const own = (n: string, name: string, picture: string | null, extra: Record<string, unknown> = {}): ReturnType<typeof summary> => ({
  id: OWN(n), kind: 'movie', name, poster: picture && `${art('poster', picture)}?focus=50-30`, background: picture && `${art('background', picture)}?focus=40-30`,
  logo: null as unknown as string, description: null as unknown as string, year: null, rating: null, genres: [], ...extra
} as unknown as ReturnType<typeof summary>);
const LOCALS = [
  own('01', 'Summer holiday 2019', 'tt0816692', { year: '2019' }),
  own('21', 'Garden in may', null),
  own('22', 'VID_20240712_a_very_long_name_that_no_camera_should_ever_give_to_a_video_of_a_birthday_party_with_friends', 'tt0245429'),
  own('23', 'First steps', 'tt0109830', { year: '2021', description: 'Across the kitchen, twice.', genres: ['Family'] })
];
const LOCAL = LOCALS[0]!;

type RawEpisode = [season: number, episode: number, name: string, date: string | null, overview: string | null];
const EPISODES = data.episodes as unknown as Record<string, RawEpisode[]>;
function episodes(id: string) {
  const raw: RawEpisode[] = EPISODES[id] ?? Array.from({ length: 8 }, (_, i) => [1, i + 1, `Episode ${i + 1}`, '2024-03-01', null]);
  return raw
    .map(([season, episode, name, date, overview]) => ({
      videoId: `${id}:${season}:${episode}`, season, episode, name, overview,
      thumbnail: `https://episodes.metahub.space/${id}/${season}/${episode}/w780.jpg`,
      releasedAt: date ? `${date}T00:00:00Z` : null
    }))
    .sort((a, b) => (a.season || 99) - (b.season || 99) || a.episode - b.episode);
}

function find(kind: string, id: string) {
  const mine = LOCALS.find((t) => t.id === id);
  if (mine) return mine;
  const hit = TITLES[kind as Kind]?.find((t) => t.id === id);
  if (!hit) throw new MockError(404, 'not_found', 'Title not found');
  return hit;
}
const byName = (kind: Kind, name: string) => TITLES[kind].find((t) => t.name === name)!;

/* ---------- state of the person ---------- */

interface Entry { titleId: string; kind: Kind; videoId: string; season: number | null; episode: number | null; name: string; episodeName: string | null; poster: string | null; background: string | null; positionSecs: number; durationSecs: number; watched: boolean; bingeGroup: string | null; updatedAt: string }

function entry(kind: Kind, id: string, videoId: string, positionSecs: number, watched: boolean, ago: number): Entry {
  const t = find(kind, id);
  const e = kind === 'series' ? episodes(id).find((x) => x.videoId === videoId) : undefined;
  return {
    titleId: id, kind, videoId, season: e?.season ?? null, episode: e?.episode ?? null, name: t.name, episodeName: e?.name ?? null,
    poster: t.poster, background: t.background, positionSecs, durationSecs: CLIP_SECS, watched, bingeGroup: 'mock-1080p', updatedAt: iso(ago)
  };
}
let progress: Entry[] = [
  entry('series', 'tt14688458', 'tt14688458:3:2', 252, false, 40 * MIN),
  entry('movie', 'tt15239678', 'tt15239678', 190, false, 5 * HOUR),
  entry('series', 'tt5875444', 'tt5875444:2:4', 480, false, DAY),
  entry('series', 'tt14688458', 'tt14688458:3:1', CLIP_SECS, true, DAY + HOUR),
  entry('movie', 'tt0095016', 'tt0095016', 90, false, 3 * DAY),
  entry('series', 'tt0944947', 'tt0944947:1:1', CLIP_SECS, true, 6 * DAY),
  entry('series', 'tt9140554', 'tt9140554:1:3', 330, false, 8 * DAY),
  entry('movie', 'tt1160419', 'tt1160419', CLIP_SECS, true, 20 * DAY)
];
let watchlist = [byName('movie', 'Klaus'), byName('series', 'Slow Horses'), byName('movie', 'Project Hail Mary'), byName('series', 'Silo'), byName('movie', "It's a Wonderful Life")].map((title, i) => ({ title, addedAt: iso(i * DAY) }));
let preferences = { audioLanguages: ['auto'], subtitleLanguages: [] as string[], subtitles: 'off', accountLanguage: 'de', autoplayNext: true, maxHeight: null as number | null };

/** Time of hiding by title. */
const hidden = new Map<string, string>();
const latest = (): Entry[] => {
  const seen = new Set<string>();
  return [...progress].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)).filter((p) => !seen.has(p.titleId) && seen.add(p.titleId));
};
function nextUp(kind: Kind, id: string) {
  const last = latest().find((p) => p.titleId === id);
  if (!last) return null;
  if (!last.watched) return { videoId: last.videoId, season: last.season, episode: last.episode, positionSecs: last.positionSecs };
  if (kind === 'movie') return null;
  const all = episodes(id);
  const next = all[all.findIndex((e) => e.videoId === last.videoId) + 1];
  return next ? { videoId: next.videoId, season: next.season, episode: next.episode, positionSecs: 0 } : null;
}
function remember(kind: Kind, id: string, videoId: string, positionSecs: number, watched: boolean): void {
  progress = [entry(kind, id, videoId, positionSecs, watched, 0), ...progress.filter((p) => p.videoId !== videoId)];
}

/* ---------- library ---------- */

interface File { id: string; titleId: string | null; [key: string]: unknown }
const file = (n: number, kind: Kind, path: string, name: string, titleId: string | null, extra: Record<string, unknown> = {}): File => ({
  id: `5f0c5f7e-6c5e-4c55-9d1c-0a4f2f1f7a${String(n).padStart(2, '0')}`, folder: kind === 'movie' ? 'Films' : 'Shows', path, sizeBytes: 2.1e9 + n * 9.3e8, modifiedAt: iso(n * DAY), addedAt: iso(n * DAY),
  durationSecs: 5400 + n * 311, resolution: n % 3 ? '1080p' : '2160p', videoCodec: n % 3 ? 'h264' : 'hevc', audioLanguages: n % 2 ? ['ger', 'eng'] : ['eng'],
  parsedName: name, parsedYear: null, kind, season: null, episode: null, titleId, titleName: titleId ? name : null, titlePoster: titleId ? art('poster', titleId) : null, matchLocked: false, ...extra
});
const LIBRARY: File[] = [
  file(1, 'movie', 'Summer holiday 2019.mkv', 'Summer holiday 2019', null, { titlePoster: LOCAL.poster }),
  file(2, 'movie', 'Klaus (2019)/Klaus.2019.1080p.NF.WEB-DL.DDP5.1.H.264.mkv', 'Klaus', 'tt4729430'),
  file(3, 'movie', 'Dune (2021)/Dune.2021.2160p.UHD.BluRay.HEVC.HDR.TrueHD.7.1.Atmos.mkv', 'Dune', 'tt1160419', { matchLocked: true }),
  file(4, 'movie', 'Die.Hard.1988.1080p.BluRay.x264.mkv', 'Die Hard', 'tt0095016'),
  ...[1, 2, 3, 4, 5, 6].map((e) => file(4 + e, 'series', `Slow Horses/Season 01/Slow.Horses.S01E0${e}.1080p.ATVP.WEB-DL.mkv`, 'Slow Horses', 'tt5875444', { season: 1, episode: e })),
  ...['21', '22', '23'].map((n) => ({ ...file(Number(n), 'movie', `Camera/${find('movie', OWN(n)).name}.mp4`, find('movie', OWN(n)).name, null), folder: 'Videos', sizeBytes: 2.4e8, durationSecs: 74, resolution: '1080p', audioLanguages: [], titlePoster: find('movie', OWN(n)).poster })),
  file(11, 'series', 'unsorted/tos.s02e01.dvdrip.avi', 'tos', null, { season: 2, episode: 1, resolution: '480p', videoCodec: 'mpeg4' })
];
let scan = { running: false, startedAt: iso(50 * MIN), finishedAt: iso(48 * MIN), filesSeen: LIBRARY.length, filesTotal: LIBRARY.length as number | null, added: 2, removed: 0, unmatched: 2, errors: [] as string[] };

/* ---------- sources ---------- */

const EXTRA = { visualTags: [] as string[], audioTags: [] as string[], languages: ['English'], addon: 'Comet' as string | null, service: 'TorBox' as string | null, cached: true as boolean | null, bingeGroup: null as string | null };
function streams(kind: Kind, id: string, videoId: string) {
  const t = find(kind, id);
  const name = t.name.replace(/[^\w]+/g, '.');
  const tail = kind === 'series' ? `.S${videoId.split(':')[1]?.padStart(2, '0')}E${videoId.split(':')[2]?.padStart(2, '0')}` : `.${t.year?.slice(0, 4)}`;
  const remote = (key: string, resolution: string | null, quality: string, encode: string, size: number, extra: Partial<typeof EXTRA> = {}) => ({
    ...EXTRA, id: `${videoId}|${key}`, origin: 'remote', resolution, quality, encode, sizeBytes: Math.round(size * 1024 ** 3),
    filename: `${name}${tail}.${resolution ?? 'SD'}.${quality.replace(' ', '.')}.${encode}-${key.toUpperCase()}.mkv`, bingeGroup: `mock-${resolution}`, ...extra
  });
  const local = LIBRARY.filter((f) => (f.titleId === id && (kind === 'movie' || `${id}:${f.season}:${f.episode}` === videoId)) || id === `local:${f.id}`);
  return [
    ...local.map((f) => ({ ...EXTRA, id: `${videoId}|library`, origin: 'library', filename: String(f.path).split('/').at(-1), resolution: f.resolution, quality: null, encode: String(f.videoCodec).toUpperCase(), languages: f.audioLanguages, sizeBytes: f.sizeBytes, addon: null, service: null, cached: null, bingeGroup: null })),
    ...(id.startsWith('local:') ? [] : [
      remote('flux', '2160p', 'BluRay REMUX', 'HEVC', 61.4, { visualTags: ['DV', 'HDR10'], audioTags: ['TrueHD', 'Atmos', '7.1'], languages: ['English', 'German', 'French'] }),
      remote('ntb', '2160p', 'WEB-DL', 'HEVC', 18.2, { visualTags: ['HDR10+'], audioTags: ['DD+', 'Atmos', '5.1'], languages: ['English', 'German'], cached: false }),
      remote('tigole', '1080p', 'BluRay', 'HEVC', 8.6, { audioTags: ['AAC', '5.1'], languages: ['German', 'English'] }),
      remote('cakes', '1080p', 'WEB-DL', 'AVC', 4.9, { audioTags: ['DD+', '5.1'], addon: 'MediaFusion' }),
      remote('broken', '1080p', 'WEBRip', 'AVC', 3.1, { addon: 'MediaFusion' }),
      remote('syncopy', '720p', 'WEB-DL', 'AVC', 1.8, { languages: ['English', 'Japanese'], cached: null }),
      remote('old', null, 'DVDRip', 'XviD', 0.7, { service: null, addon: 'Torrentio', cached: false })
    ])
  ];
}

/* ---------- routes ---------- */

let mood = 'none';
const wait = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));
const r = new MockRouter();

r.get('/api/v1/auth/me', () =>
  mood === 'viewer' || mood === 'folder' ? devUser({ roles: [], groups: ['family'], permissions: mood === 'folder' ? [] : ['media.watch'] }) : devUser()
);
authRoutes(r);
const FIRST = '00000000-0000-0000-0000-000000000000';
let persons = [{ id: FIRST, name: 'Robin', color: 0 }];
r.get('/api/v1/people', ({ cookie }) => ({ items: persons, current: persons.find((p) => cookie.includes(`acheron_person=${p.id}`))?.id ?? FIRST, max: 6 }));
r.post('/api/v1/people', ({ body }) => {
  const person = { ...(body as { name: string; color: number }), id: crypto.randomUUID() };
  persons.push(person);
  return person;
});
r.put('/api/v1/people/:id', ({ params, body }) => {
  persons = persons.map((p) => (p.id === params.id ? { ...p, ...(body as { name: string; color: number }) } : p));
  return persons.find((p) => p.id === params.id);
});
r.delete('/api/v1/people/:id', ({ params }) => void (persons = persons.filter((p) => p.id !== params.id)));
r.get('/api/v1/instance', () => ({ name: 'Acheron', version: '0.2.4', sourcesConfigured: true, libraryConfigured: mood !== 'empty', catalog: mood !== 'folder', library: mood !== 'viewer' }));
r.get('/api/v1/status', () => ({
  aiostreams: { configured: true, ok: true, version: '2.38.1', error: null },
  library: scan,
  playback: { active: sessions.size, maxSessions: 12, maxTranscodes: 2 }
}));
const opinions = new Map<string, boolean>();
const RECOMMENDED: Record<string, [string, string]> = { 'because:tt1160419': ['Because you watched Dune', 'Adventure'], 'theme:futuristic': ['Futuristic worlds', 'Sci-Fi'] };
function recommended(id: string) {
  const [title, genre] = RECOMMENDED[id] ?? [];
  if (!title || !genre) return null;
  const items = [...TITLES.movie, ...TITLES.series].filter((t) => t.genres.includes(genre) && opinions.get(t.id) !== false);
  return { id, title, note: null, style: 'poster', catalogId: null, items, progress: [] };
}
r.get('/api/v1/home/rows/:id', ({ params }) => {
  const row = recommended(params.id!);
  if (!row) throw new MockError(404, 'not_found', 'Row not found');
  return row;
});
r.put('/api/v1/titles/:kind/:id/opinion', ({ params, body }) => {
  if (body.liked === null) opinions.delete(params.id!);
  else opinions.set(params.id!, body.liked as boolean);
});
r.get('/api/v1/home', () => {
  if (mood === 'empty') return { heroes: [], rows: [] };
  const row = (id: string, title: string, items: unknown[], catalogId: string | null = null) => ({ id, title, note: null, style: 'poster', catalogId, items, progress: [] });
  const local = [...LOCALS, find('movie', 'tt4729430'), find('movie', 'tt1160419'), find('movie', 'tt0095016'), find('series', 'tt5875444')];
  return {
    heroes: [byName('movie', 'Dune: Part Two'), ...[0, 1, 2].flatMap((i) => [TITLES.series[i]!, TITLES.movie[i]!])].slice(0, 6),
    rows: [
      { id: 'continue', title: 'Continue watching', note: null, style: 'progress', catalogId: null, items: [], progress: latest().filter((p) => !p.watched && p.updatedAt > (hidden.get(p.titleId) ?? '')) },
      row('watchlist', 'My list', watchlist.map((w) => w.title)),
      row('popular-movie', 'Popular movies', TITLES.movie.slice(0, 30), 'popular-movie'),
      recommended('because:tt1160419')!,
      recommended('theme:futuristic')!,
      row('popular-series', 'Popular series', TITLES.series.slice(0, 30), 'popular-series'),
      row('library', 'On this server', mood === 'viewer' ? [] : local),
      row('new-movie', 'New movies', [...TITLES.movie].reverse().slice(0, 30), 'new-movie')
    ]
  };
});
r.delete('/api/v1/home/continue/:id', ({ params }) => void hidden.set(params.id!, iso()));

const GENRES = ['Action', 'Adventure', 'Animation', 'Comedy', 'Crime', 'Drama', 'Family', 'Fantasy', 'Mystery', 'Romance', 'Sci-Fi', 'Thriller', 'Western'];
const CATALOGS = (['movie', 'series'] as Kind[]).flatMap((kind) => [
  { id: `popular-${kind}`, kind, name: 'Popular', genres: GENRES, genreRequired: false, searchable: true, paged: true },
  { id: `new-${kind}`, kind, name: 'New', genres: GENRES, genreRequired: false, searchable: false, paged: true }
]);
r.get('/api/v1/catalogs', () => ({ items: mood === 'empty' ? [] : CATALOGS }));
r.get('/api/v1/catalogs/:id', async ({ params, query }) => {
  const [order, kind] = params.id!.split('-') as [string, Kind];
  const genre = query.get('genre');
  const skip = Number(query.get('skip') ?? 0);
  const all = (order === 'new' ? [...TITLES[kind]].reverse() : TITLES[kind]).filter((t) => !genre || t.genres.includes(genre));
  if (skip > 0) await wait(400);
  return { items: all.slice(skip, skip + 24), nextSkip: skip + 24 < all.length ? skip + 24 : null };
});
r.get('/api/v1/search', async ({ query }) => {
  await wait(250);
  const q = (query.get('q') ?? '').toLowerCase();
  return { items: [...TITLES.movie, ...TITLES.series].filter((t) => t.name.toLowerCase().includes(q)) };
});
r.put('/api/v1/titles/:kind/:id/import', async ({ body }) => ({ saved: (body as { videos: unknown[] }).videos.length, kept: 0, unknown: 0 }));
/** Pictures of other films stand for places of the video. */
const scenes = (id: string) => {
  if (id === OWN('21')) return [];
  const chapters = id === 'tt4729430' ? ['The academy', 'Smeerensburg', 'A letter', 'The toy maker', 'Winter', 'The last night'] : null;
  return ['tt0172495', 'tt0816692', 'tt0903747', 'tt1375666', 'tt15398776', 'tt1160419'].map((x, i) => ({ atSecs: 12.5 + i * 47, title: chapters?.[i] ?? null, picture: art('background', x) }));
};
const edits = new Map<string, Record<string, unknown>>();
const chosen = new Map<string, string>();
r.get('/api/v1/titles/:kind/:id/related', async ({ params }) => {
  await wait(500);
  const kind = params.kind as Kind;
  const t = find(kind, params.id!);
  const row = (id: string, title: string, items: unknown[]) => ({ id, title, note: null, style: 'poster', catalogId: null, items, progress: [] });
  const others = [...TITLES[kind], ...TITLES[kind === 'movie' ? 'series' : 'movie']].filter((x) => x.id !== t.id);
  const alike = others.filter((x) => x.genres.some((g) => t.genres.includes(g)));
  if (LOCALS.some((x) => x.id === t.id)) return { rows: [row('library', 'More from the library', [...LOCALS.filter((x) => x.id !== t.id), ...TITLES.movie.slice(8, 12)]), row('picks', 'Picked for you', others.slice(10, 30))] };
  const family = others.filter((x) => x.name.split(':')[0] === t.name.split(':')[0]);
  return {
    rows: [
      ...(family.length ? [row(`family:${t.id}`, 'From the same franchise', family)] : []),
      row(`like:${t.id}`, 'More like this', alike.slice(0, 20)),
      row('director:Denis Villeneuve', 'Directed by Denis Villeneuve', others.slice(20, 25)),
      row('because:tt1160419', 'Because you liked Dune', others.slice(30, 50))
    ]
  };
});
r.get('/api/v1/library/titles/:kind/:id', ({ params }) => {
  const t = find(params.kind!, params.id!);
  const none = { name: null, year: null, description: null, rating: null, runtime: null, country: null, genres: [], cast: [], directors: [] };
  return {
    original: { ...t, runtime: null, cast: [], directors: [], writers: [], country: null, awards: null, releasedAt: null, trailer: null, episodes: [] },
    edit: { ...none, ...edits.get(t.id) }, poster: chosen.has(`${t.id}/poster`) ? 'chosen' : 'automatic', background: chosen.has(`${t.id}/background`) ? 'chosen' : 'automatic',
    files: LIBRARY.filter((f) => f.titleId === t.id || t.id === `local:${f.id}`).map((f) => ({ id: f.id, name: String(f.path).split('/').at(-1), durationSecs: f.durationSecs }))
  };
});
r.put('/api/v1/library/titles/:kind/:id', ({ params, body }) => void edits.set(params.id!, body));
r.post('/api/v1/library/titles/:kind/:id/images/:slot/frame', ({ params, body }) => void chosen.set(`${params.id}/${params.slot}`, framePicture(body.atSecs)));
r.put('/api/v1/library/titles/:kind/:id/images/:slot', ({ params }) => void chosen.set(`${params.id}/${params.slot}`, framePicture(5)));
r.delete('/api/v1/library/titles/:kind/:id/images/:slot', ({ params }) => void chosen.delete(`${params.id}/${params.slot}`));
const FRAMES = ['tt0172495', 'tt0816692', 'tt0903747', 'tt1375666', 'tt15398776', 'tt1160419'];
const framePicture = (at: number): string => art('background', FRAMES[Math.floor(at / 10) % FRAMES.length]!);

r.get('/api/v1/titles/:kind/:id', ({ params }) => {
  const kind = params.kind as Kind;
  const t = find(kind, params.id!);
  const row = [...data.movies, ...data.series].find((x) => x.id === t.id);
  const local = LOCALS.includes(t);
  const edit = Object.fromEntries(Object.entries(edits.get(t.id) ?? {}).filter(([, v]) => (Array.isArray(v) ? v.length : v !== null)));
  const files = mood === 'viewer' ? [] : LIBRARY.filter((f) => f.titleId === t.id || t.id === `local:${f.id}`);
  return {
    ...t,
    poster: chosen.get(`${t.id}/poster`) ?? t.poster, background: chosen.get(`${t.id}/background`) ?? t.background,
    writers: local ? [] : ['Jon Spaihts', 'Frank Herbert'], awards: row?.rating && row.rating > 8 ? 'Won 6 Oscars. 178 wins and 295 nominations in total' : null,
    releasedAt: local || !t.year ? null : `${t.year.slice(0, 4)}-09-15T00:00:00Z`,
    files: files.map((f) => ({
      id: f.id, videoId: kind === 'series' ? `${t.id}:${f.season}:${f.episode}` : t.id, name: String(f.path).split('/').at(-1), folder: f.folder, sizeBytes: f.sizeBytes, durationSecs: f.durationSecs,
      resolution: f.resolution, videoCodec: f.videoCodec, audioLanguages: f.audioLanguages, modifiedAt: f.modifiedAt, addedAt: f.addedAt, scenes: kind === 'movie' ? scenes(t.id) : []
    })),
    runtime: row?.runtime ?? null, cast: row?.cast ?? [], directors: row?.directors ?? [], country: row?.country ?? null, trailer: row?.trailer ?? null,
    episodes: kind === 'series' ? episodes(t.id) : [],
    inWatchlist: watchlist.some((w) => w.title.id === t.id),
    opinion: opinions.get(t.id) ?? null,
    editable: mood !== 'viewer' && files.length > 0,
    progress: progress.filter((p) => p.titleId === t.id),
    next: nextUp(kind, t.id),
    ...edit,
    libraryVideoIds: local ? [t.id] : LIBRARY.filter((f) => f.titleId === t.id).map((f) => (kind === 'series' ? `${t.id}:${f.season}:${f.episode}` : t.id))
  };
});
r.get('/api/v1/titles/:kind/:id/streams', async ({ params, query }) => {
  await wait(900);
  if (mood === 'empty') return { items: [], errors: [] };
  return { items: streams(params.kind as Kind, params.id!, query.get('videoId') ?? params.id!), errors: ['Jackettio: no answer within 15 seconds'] };
});
r.put('/api/v1/titles/:kind/:id/watched', ({ params, body }) => {
  for (const v of body.videoIds as string[]) {
    if (body.watched) remember(params.kind as Kind, params.id!, v, CLIP_SECS, true);
    else progress = progress.filter((p) => p.videoId !== v);
  }
});

r.post('/api/v1/playback', async ({ body }) => {
  await prepareClip();
  await wait(500);
  const kind = body.kind as Kind;
  const list = streams(kind, body.titleId, body.videoId);
  const stream = body.streamId ? list.find((s) => s.id === body.streamId) : list[0];
  if (!stream) throw new MockError(404, 'stream_expired', 'This source is no longer known. Choose one from the current list.');
  if (stream.id.endsWith('broken')) throw new MockError(502, 'source_unplayable', 'The service did not deliver a video file.');
  const known = progress.find((p) => p.videoId === body.videoId);
  const direct = stream.origin === 'library' && !body.maxHeight && !body.audioIndex;
  const audio = body.audioIndex === 2 ? 1 : 0;
  const start = body.startSecs ?? (known?.watched ? 0 : (known?.positionSecs ?? 0));
  const session = openSession({ direct, start, audio });
  const t = find(kind, body.titleId);
  const all = kind === 'series' ? episodes(t.id) : [];
  const at = all.findIndex((e) => e.videoId === body.videoId);
  Object.assign(session, { kind, titleId: t.id, videoId: body.videoId });
  return {
    id: session.id, mode: direct ? 'direct' : body.maxHeight ? 'transcode' : 'remux', durationSecs: CLIP_SECS, offsetSecs: offsetOf(session), startSecs: start,
    videoCodec: 'vp9', width: 1280, height: 720, hdr: false, audioIndex: audio + 1,
    audioTracks: [
      { index: 1, language: 'ger', label: 'German', codec: 'opus', channels: 6, default: true },
      { index: 2, language: 'eng', label: 'English', codec: 'opus', channels: 2, default: false }
    ],
    subtitles: [
      { id: 0, language: 'ger', label: 'German', forced: false },
      { id: 1, language: 'eng', label: 'English', forced: false },
      { id: 2, language: 'eng', label: 'English for the hard of hearing', forced: false }
    ],
    chapters: [
      { title: 'Cold open', startSecs: 0, endSecs: 40 }, { title: 'Opening', startSecs: 40, endSecs: 95 }, { title: 'The crossing', startSecs: 95, endSecs: 330 },
      { title: 'The other shore', startSecs: 330, endSecs: 560 }, { title: 'End credits', startSecs: 560, endSecs: 600 }
    ],
    createdAt: iso(), url: `/api/v1/playback/${session.id}/${direct ? 'file' : 'hls/index.m3u8'}`, stream,
    title: { id: t.id, kind, name: t.name, episodeName: all[at]?.name ?? null, season: all[at]?.season ?? null, episode: all[at]?.episode ?? null, videoId: body.videoId, poster: t.poster, background: t.background },
    nextEpisode: all[at + 1] ?? null
  };
});
r.post('/api/v1/playback/:id/progress', ({ params, body }) => {
  const s = sessions.get(params.id!) as { kind?: Kind; titleId?: string; videoId?: string } | undefined;
  if (!s) throw new MockError(404, 'not_found', 'Session not found');
  remember(s.kind!, s.titleId!, s.videoId!, body.positionSecs, body.positionSecs / body.durationSecs >= 0.92);
});
r.delete('/api/v1/playback/:id', ({ params }) => void sessions.delete(params.id!));

r.get('/api/v1/watchlist', () => ({ items: mood === 'empty' ? [] : watchlist }));
r.put('/api/v1/watchlist/:kind/:id', ({ params }) => {
  const added = { title: find(params.kind!, params.id!) as (typeof watchlist)[number]['title'], addedAt: iso() };
  watchlist = [added, ...watchlist];
  return added;
});
r.delete('/api/v1/watchlist/:kind/:id', ({ params }) => void (watchlist = watchlist.filter((w) => w.title.id !== params.id)));
const seenTitles = () => (mood === 'empty' ? [] : latest()).map((p) => ({ latest: p, watched: progress.filter((x) => x.titleId === p.titleId && x.watched).length }));
let tierTitles: { id: string; kind: Kind; name: string; poster: string | null; tier: string }[] = [];
let share: string | null = null;
r.get('/api/v1/seen', () => ({ items: seenTitles() }));
r.get('/api/v1/tiers', () => ({ titles: tierTitles, share }));
r.put('/api/v1/tiers', ({ body }) => {
  tierTitles = (body.titles as { id: string; tier: string }[]).map(({ id, tier }) => {
    const p = seenTitles().find((s) => s.latest.titleId === id)!.latest;
    return { id, kind: p.kind, name: p.name, poster: p.poster, tier };
  });
});
r.put('/api/v1/tiers/share', () => ({ titles: tierTitles, share: (share ??= crypto.randomUUID()) }));
r.delete('/api/v1/tiers/share', () => void (share = null));
r.get('/api/v1/shared-tiers/:id', ({ params }) => {
  if (params.id !== share) throw new MockError(404, 'not_found', 'Tier list not found');
  return { name: 'Robin', titles: tierTitles };
});
r.get('/api/v1/history', () => ({ items: mood === 'empty' ? [] : [...progress].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt)), nextCursor: null }));
r.delete('/api/v1/history/:id', ({ params, query }) => {
  const video = query.get('videoId');
  progress = progress.filter((p) => p.titleId !== params.id || (video !== null && p.videoId !== video));
});
r.get('/api/v1/preferences', () => preferences);
r.put('/api/v1/preferences', ({ body }) => (preferences = { ...body, accountLanguage: 'de' }));

const SHARED = [{ folder: 'Media', files: 14, groups: [] as string[] }, { folder: 'Media/Holidays', files: 2, groups: ['Travel club'] }];
r.get('/api/v1/library/folders', () => ({ items: SHARED }));
r.put('/api/v1/library/folders', ({ body }) => {
  const entry = SHARED.find((f) => f.folder === body.folder);
  if (entry) entry.groups = body.groups;
});
r.get('/api/v1/library/files', () => ({ items: mood === 'empty' ? [] : LIBRARY }));
r.put('/api/v1/library/files/:id/match', ({ params, body }) => {
  const f = LIBRARY.find((x) => x.id === params.id);
  if (!f) throw new MockError(404, 'not_found', 'File not found');
  if (body.automatic) return Object.assign(f, { titleId: null, titleName: null, titlePoster: null, matchLocked: false });
  const t = body.titleId ? find(body.kind, body.titleId) : null;
  return Object.assign(f, { ...body, titleName: t?.name ?? null, titlePoster: t?.poster ?? null, matchLocked: true });
});
r.get('/api/v1/library/scan', () => {
  if (scan.running) {
    const seen = Math.min(LIBRARY.length, Math.floor((Date.now() - Date.parse(scan.startedAt)) / 900));
    scan = seen < LIBRARY.length ? { ...scan, filesSeen: seen } : { ...scan, running: false, filesSeen: seen, finishedAt: iso(), added: 0 };
  }
  return scan;
});
r.post('/api/v1/library/scan', () => {
  if (scan.running) throw new MockError(409, 'conflict', 'A scan is already running.');
  scan = { ...scan, running: true, startedAt: iso(), filesSeen: 0 };
});

export function mockApi(): Plugin[] {
  return [
    {
      name: 'acheron-mock-media',
      configureServer(server) {
        server.middlewares.use((req, res, next) => {
          mood = /[?&]mock=(\w+)/.exec(req.url ?? '')?.[1] ?? mood;
          void (async () => {
            if (await serveMedia(req, res)) return;
            const frame = /^\/api\/v1\/library\/files\/[^/]+\/frame\?.*at=([\d.]+)/.exec(req.url ?? '');
            if (frame) {
              await wait(600);
              res.writeHead(302, { Location: framePicture(Number(frame[1])) }).end();
              return;
            }
            const reading = req.method === 'GET' && req.url?.startsWith('/api/v1/') && !req.url.includes('/auth/');
            if (reading && mood === 'slow') await wait(4000);
            if (reading && mood === 'error') {
              res.writeHead(503, { 'Content-Type': 'application/problem+json' }).end(JSON.stringify({ status: 503, code: 'unavailable', detail: 'The metadata addon does not answer.' }));
              return;
            }
            next();
          })().catch(next);
        });
      }
    },
    mockPlugin('acheron-mock', r)
  ];
}
