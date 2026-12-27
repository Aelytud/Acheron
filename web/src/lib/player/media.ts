import type Hls from 'hls.js';
import type { PlaylistLoaderConstructor } from 'hls.js';
import type { PlaybackSession } from '$lib/types/playback.js';
import type { Traffic } from './traffic.js';

/** `source`: the server found out during playback that the source cannot be read. */
export type MediaFailure = 'network' | 'source' | 'decode';

const BAD_GATEWAY = 502;

export interface Attachment {
  /** Whether this second of the media element can be reached without a new session. */
  reaches(at: number): boolean;
  /** How far the server has prepared the video; null when the file is played as it is. */
  readyTo(): number | null;
  detach(): void;
}

/** The very end of a growing playlist would only wait for the next segment. */
const EDGE_SECS = 0.5;
/** Less than this ahead of the position: look for new segments every second. */
const SHORT_SECS = 20;
const NATIVE_HLS = 'application/vnd.apple.mpegurl';

function empty(video: HTMLVideoElement): void {
  video.removeAttribute('src');
  video.load();
}

function native(video: HTMLVideoElement, session: PlaybackSession, start: number, fail: (why: MediaFailure) => void): Attachment {
  const direct = session.mode === 'direct';
  const toStart = (): void => {
    if (start > 0) video.currentTime = start;
  };
  const onError = (): void => fail(video.error?.code === MediaError.MEDIA_ERR_NETWORK ? 'network' : 'decode');
  video.addEventListener('loadedmetadata', toStart, { once: true });
  video.addEventListener('error', onError);
  video.src = session.url;
  return {
    reaches(at) {
      if (direct) return true;
      const { seekable } = video;
      return seekable.length > 0 && at >= seekable.start(0) && at <= seekable.end(seekable.length - 1) - EDGE_SECS;
    },
    readyTo: () => (!direct && video.seekable.length > 0 ? video.seekable.end(video.seekable.length - 1) : null),
    detach() {
      video.removeEventListener('loadedmetadata', toStart);
      video.removeEventListener('error', onError);
      empty(video);
    }
  };
}

/**
 * hls.js reads a growing playlist again after one target duration. A new session has a single
 * segment, so the next one would be found just when the first has played out. The interval cannot
 * be configured; a smaller target duration has the same effect.
 */
function eagerLoader(HlsPlayer: typeof Hls, isShort: () => boolean): PlaylistLoaderConstructor {
  const Loader = HlsPlayer.DefaultConfig.loader as PlaylistLoaderConstructor;
  return class extends Loader {
    override load(...[context, config, callbacks]: Parameters<InstanceType<PlaylistLoaderConstructor>['load']>): void {
      super.load(context, config, {
        ...callbacks,
        onSuccess(response, ...rest) {
          if (typeof response.data === 'string' && isShort()) {
            response.data = response.data.replace(/^#EXT-X-TARGETDURATION:\d+/m, '#EXT-X-TARGETDURATION:1');
          }
          callbacks.onSuccess(response, ...rest);
        }
      });
    }
  };
}

function viaHls(HlsPlayer: typeof Hls, video: HTMLVideoElement, session: PlaybackSession, start: number, fail: (why: MediaFailure) => void, traffic: Traffic): Attachment {
  // The playlist is a window that moves with the position, but it is no live stream to catch up with.
  let from = 0;
  let to = 0;
  const hls = new HlsPlayer({
    startPosition: start,
    backBufferLength: 120,
    maxBufferLength: 45,
    maxMaxBufferLength: 120,
    pLoader: eagerLoader(HlsPlayer, () => to - video.currentTime < SHORT_SECS)
  });
  let recovered = false;
  hls.on(HlsPlayer.Events.LEVEL_UPDATED, (_event, { details }) => {
    from = details.fragmentStart;
    to = details.edge;
  });
  hls.on(HlsPlayer.Events.FRAG_LOADED, (_event, { frag }) => {
    const { total, loaded, loading } = frag.stats;
    traffic.add({ bytes: total || loaded, secs: frag.duration, asked: loading.start, first: loading.first, end: loading.end });
  });
  hls.on(HlsPlayer.Events.ERROR, (_event, data) => {
    if (!data.fatal) return;
    if (data.type === HlsPlayer.ErrorTypes.MEDIA_ERROR && !recovered) {
      recovered = true;
      hls.recoverMediaError();
      return;
    }
    if (data.type !== HlsPlayer.ErrorTypes.NETWORK_ERROR) fail('decode');
    else fail(data.response?.code === BAD_GATEWAY ? 'source' : 'network');
  });
  hls.loadSource(session.url);
  hls.attachMedia(video);
  return {
    reaches: (at) => at >= from && at <= to - EDGE_SECS,
    readyTo: () => (to > 0 ? to : null),
    detach: () => hls.destroy()
  };
}

/** Connects a session to the media element, `start` in seconds of that element. */
export async function attach(
  video: HTMLVideoElement,
  session: PlaybackSession,
  start: number,
  fail: (why: MediaFailure) => void,
  traffic: Traffic
): Promise<Attachment> {
  if (session.mode === 'direct') return native(video, session, start, fail);
  if ('MediaSource' in window) {
    // Fails offline, and in a tab that is older than the running version.
    const { default: HlsPlayer } = await import('hls.js').catch(() => {
      throw new Error('A part of the player did not load. Reload the page and try again.');
    });
    if (HlsPlayer.isSupported()) return viaHls(HlsPlayer, video, session, start, fail, traffic);
  }
  if (video.canPlayType(NATIVE_HLS)) return native(video, session, start, fail);
  throw new Error('This browser cannot play streams.');
}
