/*
 * Playback sessions of the mock: a ten minute clip made with ffmpeg on first use (dev/.media, not
 * committed). It behaves like the server: HLS sessions start at an offset, their playlist is a
 * moving window, seeking further needs a new session; library files are plain files
 * with range requests.
 */
import { execFile } from 'node:child_process';
import { createReadStream, existsSync } from 'node:fs';
import { mkdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const run = promisify(execFile);
const DIR = fileURLToPath(new URL('.media/', import.meta.url));
export const CLIP_SECS = 600;
const SEGMENT_SECS = 4;
const FPS = 8;
const SEGMENTS = CLIP_SECS / SEGMENT_SECS;
/** Segments ready at once and segments added per second. */
const HEAD_START = 6;
const SPEED = 1;
/** Older segments leave the playlist. */
const WINDOW = 90;

export interface MockSession {
  id: string;
  direct: boolean;
  /** Index of the first segment. */
  first: number;
  audio: number;
  openedAt: number;
}
export const sessions = new Map<string, MockSession>();

let ready: Promise<void> | null = null;

/** Makes the clip once: a still with a running clock, and two audio tracks with different tones. */
export function prepareClip(): Promise<void> {
  ready ??= (async () => {
    if (existsSync(DIR)) return;
    const work = `${DIR.slice(0, -1)}.tmp`;
    await rm(work, { recursive: true, force: true });
    await mkdir(work, { recursive: true });
    const picture = await fetch('https://images.metahub.space/background/medium/tt1160419/img')
      .then(async (r) => (r.ok ? Buffer.from(await r.arrayBuffer()) : null))
      .catch(() => null);
    if (picture) {
      await writeFile(`${work}/original.jpg`, picture);
      await run('ffmpeg', ['-v', 'error', '-i', `${work}/original.jpg`, '-vf', 'scale=960:540:force_original_aspect_ratio=increase,crop=960:540', `${work}/still.png`]);
    }
    const video = picture ? ['-loop', '1', '-framerate', String(FPS), '-i', `${work}/still.png`] : ['-f', 'lavfi', '-i', `testsrc2=size=960x540:rate=${FPS}`];
    const clock = "drawtext=text='%{pts\\:hms}':x=(w-tw)/2:y=h*0.42:fontsize=44:fontcolor=white:box=1:boxcolor=black@0.6:boxborderw=12,format=yuv420p";
    // VP9 and Opus: every browser build plays them, also those without H.264.
    await run('ffmpeg', [
      '-v', 'error', ...video,
      '-f', 'lavfi', '-i', 'sine=frequency=220:sample_rate=48000', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000',
      '-map', '0:v', '-map', '1:a', '-map', '2:a', '-t', String(CLIP_SECS), '-vf', clock,
      '-c:v', 'libvpx-vp9', '-deadline', 'realtime', '-cpu-used', '8', '-row-mt', '1', '-b:v', '200k', '-threads', '8', '-g', String(FPS * SEGMENT_SECS), '-keyint_min', String(FPS * SEGMENT_SECS),
      '-c:a', 'libopus', '-b:a', '48k', '-af', 'volume=0.05', `${work}/both.mp4`
    ]);
    for (const track of [0, 1]) {
      await mkdir(`${work}/${track}`);
      await run('ffmpeg', [
        '-v', 'error', '-i', `${work}/both.mp4`, '-map', '0:v', '-map', `0:a:${track}`, '-c', 'copy',
        '-f', 'hls', '-hls_segment_type', 'fmp4', '-hls_time', String(SEGMENT_SECS), '-hls_playlist_type', 'vod',
        '-hls_segment_filename', `${work}/${track}/%05d.m4s`, `${work}/${track}/index.m3u8`
      ]);
    }
    await run('ffmpeg', ['-v', 'error', '-i', `${work}/both.mp4`, '-map', '0:v', '-map', '0:a:0', '-c', 'copy', '-movflags', '+faststart', `${work}/clip.mp4`]);
    await rm(`${work}/both.mp4`);
    await rename(work, DIR);
  })();
  return ready;
}

export function openSession(options: { direct: boolean; start: number; audio: number }): MockSession {
  const session: MockSession = {
    id: crypto.randomUUID(),
    direct: options.direct,
    first: options.direct ? 0 : Math.min(SEGMENTS - 2, Math.floor(options.start / SEGMENT_SECS)),
    audio: options.audio,
    openedAt: Date.now()
  };
  sessions.set(session.id, session);
  return session;
}
export const offsetOf = (s: MockSession): number => s.first * SEGMENT_SECS;

const lastSegment = (s: MockSession): number => Math.min(SEGMENTS, s.first + HEAD_START + Math.floor(((Date.now() - s.openedAt) / 1000) * SPEED));

function playlist(s: MockSession): string {
  const last = lastSegment(s);
  const first = Math.max(s.first, last - WINDOW);
  const lines = ['#EXTM3U', '#EXT-X-VERSION:7', `#EXT-X-TARGETDURATION:${SEGMENT_SECS}`, `#EXT-X-MEDIA-SEQUENCE:${first - s.first}`, '#EXT-X-MAP:URI="init.mp4"'];
  for (let i = first; i < last; i++) lines.push(`#EXTINF:${SEGMENT_SECS}.0,`, `${String(i).padStart(5, '0')}.m4s`);
  if (last === SEGMENTS) lines.push('#EXT-X-ENDLIST');
  return lines.join('\n') + '\n';
}

const LINES = ['The beginning is a very delicate time.', '<i>Know then that it is the year 10191.</i>', 'We do not have long.\nThe tide turns at dawn.', 'Then we cross tonight.', 'And who pays the ferryman?'];
function subtitles(s: MockSession): string {
  const stamp = (t: number): string => new Date(t * 1000).toISOString().slice(11, 23);
  const offset = offsetOf(s);
  const end = (s.direct ? SEGMENTS : lastSegment(s)) * SEGMENT_SECS;
  let out = 'WEBVTT\n\n';
  for (let t = Math.ceil(offset / 5) * 5; t < end; t += 5) out += `${stamp(t - offset)} --> ${stamp(t - offset + 3.8)}\n${LINES[(t / 5) % LINES.length]}\n\n`;
  return end === CLIP_SECS ? `${out}NOTE complete\n` : out;
}

async function sendFile(req: IncomingMessage, res: ServerResponse, path: string, type: string): Promise<void> {
  const { size } = await stat(path);
  const range = /bytes=(\d+)-(\d*)/.exec(req.headers.range ?? '');
  const from = range ? Number(range[1]) : 0;
  const to = range?.[2] ? Math.min(Number(range[2]), size - 1) : size - 1;
  res.writeHead(range ? 206 : 200, {
    'Content-Type': type,
    'Accept-Ranges': 'bytes',
    'Content-Length': to - from + 1,
    ...(range ? { 'Content-Range': `bytes ${from}-${to}/${size}` } : {})
  });
  createReadStream(path, { start: from, end: to }).on('error', () => res.destroy()).pipe(res);
}

/** Answers media requests; false = not one of them. */
export async function serveMedia(req: IncomingMessage, res: ServerResponse): Promise<boolean> {
  const m = /^\/api\/v1\/playback\/([\w-]+)\/(file|hls|subtitles)(?:\/([\w.]+))?$/.exec((req.url ?? '').split('?')[0]!);
  if (!m || req.method !== 'GET') return false;
  const session = sessions.get(m[1]!);
  if (!session) {
    res.writeHead(404, { 'Content-Type': 'application/problem+json' }).end(JSON.stringify({ status: 404, code: 'not_found', detail: 'Session not found' }));
    return true;
  }
  await prepareClip();
  if (m[2] === 'subtitles') {
    res.writeHead(200, { 'Content-Type': 'text/vtt' }).end(subtitles(session));
  } else if (m[2] === 'file') {
    await sendFile(req, res, `${DIR}clip.mp4`, 'video/mp4');
  } else if (m[3] === 'index.m3u8') {
    res.writeHead(200, { 'Content-Type': 'application/vnd.apple.mpegurl', 'Cache-Control': 'no-store' }).end(playlist(session));
  } else {
    const body = await readFile(`${DIR}${session.audio}/${m[3]}`).catch(() => null);
    res.writeHead(body ? 200 : 404, { 'Content-Type': 'video/mp4' }).end(body);
  }
  return true;
}
