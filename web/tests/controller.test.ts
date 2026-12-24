/*
 * The real PlayerController, loaded through Vite, against a fake browser and a fake server that
 * knows two slots and rejects audio indexes a file does not have.
 */
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { after, afterEach, before, beforeEach, test } from 'node:test';
import { createServer, type ViteDevServer } from 'vite';
import type { PlayerController as Controller, PlayRequest } from '../src/lib/player/controller.svelte.ts';
import type { AudioTrack, OpenPlayback } from '../src/lib/types/playback.ts';

const audio = (index: number, language: string): AudioTrack => ({ index, language, label: language, codec: 'aac', channels: 2, default: false });
/** The same languages at other places, as in real files. */
const FILES: Record<string, AudioTrack[]> = {
  first: [audio(1, 'ger'), audio(2, 'eng')],
  second: [audio(3, 'de'), audio(5, 'jpn'), audio(6, 'en')],
  japanese: [audio(1, 'jpn')]
};
const SLOTS = 2;

let vite: ViteDevServer;
let PlayerController: typeof Controller;
let player: Controller;
let opened: OpenPlayback[];
let active: Set<string>;
let answerMs: number;
let broken: Set<string>;

class Video extends EventTarget {
  volume = 1;
  muted = false;
  readyState = 0;
  videoWidth = 0;
  videoHeight = 0;
  currentTime = 0;
  duration = 600;
  ended = false;
  seeking = false;
  error = null;
  src = '';
  buffered = { length: 0 };
  removeAttribute(): void {}
  load(): void {}
  pause(): void {}
  async play(): Promise<void> {
    this.dispatchEvent(new Event('playing'));
  }
}

const json = (status: number, body: unknown): Response => new Response(status === 204 ? null : JSON.stringify(body), { status });
const problem = (status: number, code: string): Response => json(status, { code, detail: code });

async function server(input: string, init: RequestInit): Promise<Response> {
  const id = /playback\/([^/]+)/.exec(input)?.[1];
  if (init.method === 'DELETE') active.delete(id!);
  if (id) return json(204, null);
  const order = JSON.parse(String(init.body)) as OpenPlayback;
  opened.push(order);
  const file = order.streamId ?? 'first';
  if (active.size >= SLOTS) return problem(503, 'too_many_sessions');
  // The conversion holds its slot while it starts, and gives it back when the client hangs up.
  const session = `s${opened.length}`;
  active.add(session);
  await new Promise<void>((done, stop) => {
    setTimeout(done, answerMs);
    init.signal?.addEventListener('abort', () => {
      active.delete(session);
      stop(new DOMException('aborted', 'AbortError'));
    });
  });
  const tracks = FILES[file]!;
  const refused = broken.has(order.videoId) ? problem(502, 'source_unplayable') : null;
  if (refused || (order.audioIndex !== null && !tracks.some((t) => t.index === order.audioIndex))) {
    active.delete(session);
    return refused ?? problem(422, 'invalid');
  }
  const startSecs = order.startSecs ?? 100;
  return json(201, {
    id: session, mode: 'direct', durationSecs: 600, offsetSecs: 0, startSecs, videoCodec: 'h264', width: 1, height: 1, hdr: false,
    audioIndex: order.audioIndex ?? tracks[0]!.index, audioTracks: tracks, subtitles: [], chapters: [], createdAt: '', url: '/file',
    stream: { id: file, origin: 'remote', filename: file, sizeBytes: 1, bingeGroup: 'group' },
    title: { videoId: order.videoId }, nextEpisode: { videoId: 'e2' }
  });
}

const start: PlayRequest = { kind: 'series', titleId: 't', videoId: 'e1', streamId: null, bingeGroup: null, startSecs: null };

async function until(what: () => boolean): Promise<void> {
  for (let i = 0; i < 400 && !what(); i++) await new Promise((done) => setTimeout(done, 5));
  assert.ok(what(), 'did not happen in time');
}
const ready = (): Promise<void> => until(() => !player.opening);

before(async () => {
  const window = Object.assign(new EventTarget(), { location: { pathname: '/', search: '', assign() {} } });
  Object.assign(globalThis, {
    window,
    document: Object.assign(new EventTarget(), { hidden: false, createElement: () => ({ canPlayType: () => '' }) }),
    localStorage: { getItem: () => null, setItem() {} },
    HTMLMediaElement: { HAVE_CURRENT_DATA: 2 },
    MediaError: { MEDIA_ERR_NETWORK: 2 },
    matchMedia: () => ({ matches: false }),
    requestAnimationFrame: () => 0,
    cancelAnimationFrame() {}
  });
  // Of the kit only the API client is needed; its components expect a whole browser.
  const kit = fileURLToPath(new URL('../node_modules/@aelytud/kronos-ui/dist/platform/api.js', import.meta.url));
  vite = await createServer({ resolve: { alias: [{ find: /^@aelytud\/kronos-ui$/, replacement: kit }] }, server: { middlewareMode: true, hmr: false, ws: false }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } });
  // After the start of Vite: SvelteKit replaces the global fetch with one that refuses relative URLs.
  Object.assign(globalThis, { fetch: server });
  ({ PlayerController } = (await vite.ssrLoadModule('/src/lib/player/controller.svelte.ts')) as { PlayerController: typeof Controller });
});
after(() => vite.close());

beforeEach(async () => {
  opened = [];
  active = new Set();
  broken = new Set();
  answerMs = 5;
  player = new PlayerController(new Video() as unknown as HTMLVideoElement, {} as HTMLCanvasElement, start, null);
  await ready();
});
afterEach(async () => {
  player.destroy();
  await until(() => active.size === 0);
});

test('another source is opened without the audio index of the old file', async () => {
  player.play({ ...player.request, streamId: 'second', startSecs: player.place });
  await ready();
  assert.equal(player.problem, null);
  assert.equal(opened.at(-1)!.audioIndex, null);
  assert.equal(opened.at(-1)!.startSecs, 100);
});

test('chosen audio follows by language to another source and the next episode', async () => {
  player.setAudio(2);
  await ready();
  assert.equal(opened.at(-1)!.audioIndex, 2);
  player.play({ ...player.request, streamId: 'second' });
  await ready();
  assert.equal(player.session!.audioIndex, 6);
  player.play({ ...player.request, videoId: 'e2', streamId: null, startSecs: 0 });
  await ready();
  assert.equal(player.session!.audioIndex, 2);
  player.play({ ...player.request, streamId: 'japanese' });
  await ready();
  assert.equal(player.problem, null);
  assert.equal(player.session!.audioIndex, 1);
});

test('after the next episode failed, a source is chosen for that episode', async () => {
  broken.add('e2');
  player.play({ ...player.request, videoId: 'e2', streamId: null, startSecs: 0 });
  assert.equal(player.session, null);
  await ready();
  assert.equal(player.problem?.code, 'source_unplayable');
  assert.equal(player.request.videoId, 'e2');
  assert.equal(player.place, 0);
  broken.clear();
  player.play({ ...player.request, streamId: 'second', startSecs: player.place });
  await ready();
  assert.equal(player.session!.title.videoId, 'e2');
});

test('many quick changes hold one slot and end at the last one', async () => {
  answerMs = 40;
  for (let height = 1; height <= 6; height++) {
    player.setMaxHeight(height);
    await new Promise((done) => setTimeout(done, 10));
    assert.ok(active.size <= 1);
  }
  await ready();
  assert.equal(player.problem, null);
  assert.equal(opened.at(-1)!.maxHeight, 6);
  assert.equal(active.size, 1);
});

test('a pending seek does not carry over to the next episode', async () => {
  player.pause();
  player.setMaxHeight(480);
  player.seek(300);
  player.play({ ...player.request, videoId: 'e2', streamId: null, startSecs: 0 });
  await new Promise((done) => setTimeout(done, 500));
  await ready();
  assert.equal(opened.at(-1)!.startSecs, 0);
  assert.equal(opened.at(-1)!.videoId, 'e2');
});

test('leaving while a video opens gives the slot back, a late click takes none', async () => {
  answerMs = 40;
  player.setMaxHeight(480);
  await until(() => opened.length === 2);
  player.destroy();
  player.retry();
  await new Promise((done) => setTimeout(done, 80));
  assert.equal(opened.length, 2);
  assert.equal(active.size, 0);
});
