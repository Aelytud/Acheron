import { ApiError, errorMessage } from '@aelytud/kronos-ui';
import { browseApi } from '$lib/api/browse.js';
import { playbackApi } from '$lib/api/playback.js';
import { languageCode } from '$lib/format.js';
import type { MediaKind } from '$lib/types/media.js';
import type { AudioTrack, PlaybackSession, StreamInfo, SubtitleTrack } from '$lib/types/playback.js';
import type { OwnPreferences } from '$lib/types/system.js';
import { clientCapabilities } from './capabilities.js';
import { attach, type Attachment, type MediaFailure } from './media.js';
import { Subtitles } from './subtitles.svelte.js';
import { SessionSlot } from './slot.js';
import { Traffic } from './traffic.js';
import { initialSubtitle, matchAudio, matchSubtitle, wishesOf } from './tracks.js';

export interface PlayRequest {
  kind: MediaKind;
  titleId: string;
  videoId: string;
  streamId: string | null;
  bingeGroup: string | null;
  /** null = where the person left off, which the server knows. */
  startSecs: number | null;
}

export interface PlayerProblem {
  code: string;
  title: string;
  detail: string;
}

/** How playback goes right now, for the statistics. */
export interface PlayerStats {
  traffic: Traffic;
  /** Loaded beyond the position. */
  aheadSecs: number;
  /** Prepared by the server beyond the position; null when the file is played as it is. */
  readySecs: number | null;
  /** How often the picture stood still because nothing was loaded. */
  stops: number;
  width: number;
  height: number;
  frames: number;
  dropped: number;
  isPaused: boolean;
}

/** Height that never limits: overrides a limit from the preferences. */
export const ORIGINAL_HEIGHT = 4320;

const REPORT_MS = 10_000;
/** While paused the server only needs a sign of life (it drops silent sessions after 90 s). */
const PAUSED_REPORT_EVERY = 3;
const PAUSED_REPORTS_MAX = 60;
const SEEK_SETTLE_MS = 400;
const VOLUME_KEY = 'acheron_volume';

const PROBLEMS: Record<string, string> = {
  stream_expired: 'The list of sources is out of date',
  no_streams: 'No source found',
  source_unplayable: 'This source cannot be played',
  too_many_sessions: 'The server is busy'
};

/** Problems another source can solve. */
export const SOURCE_PROBLEMS = new Set(['stream_expired', 'source_unplayable']);

function problemOf(err: unknown): PlayerProblem {
  const code = err instanceof ApiError ? err.code : 'player';
  return { code, title: PROBLEMS[code] ?? 'Playback did not start', detail: errorMessage(err) };
}

/**
 * Plays one title. Everything the UI shows is in title time: the media element of an HLS session
 * starts at `offsetSecs`, and a seek beyond what it holds opens a new session at the target while
 * the last frame stays on screen.
 */
export class PlayerController {
  /** What is meant to play, also while it opens and after it failed. */
  request = $state.raw() as PlayRequest;
  /** Last session of that video; null until the first one is there. */
  session = $state.raw<PlaybackSession | null>(null);
  problem = $state.raw<PlayerProblem | null>(null);
  opening = $state(true);
  paused = $state(true);
  stalled = $state(false);
  ended = $state(false);
  /** A first picture was there; until then the UI shows the artwork. */
  seen = $state(false);
  /** The browser refused to start by itself: a click is needed. */
  blocked = $state(false);
  time = $state(0);
  duration = $state(0);
  bufferedTo = $state(0);
  volume = $state(1);
  muted = $state(false);
  maxHeight = $state<number | null>(null);
  readonly subtitles = new Subtitles();

  #video: HTMLVideoElement;
  #still: HTMLCanvasElement;
  #prefs: OwnPreferences | null;
  #attachment: Attachment | null = null;
  #slot = new SessionSlot(playbackApi);
  #turn = 0;
  #wantsPlay = true;
  #started = false;
  #target: number | null = null;
  /** `time` is known: a session of this video was there. Before, only the server knows it. */
  #placed = false;
  #settle: ReturnType<typeof setTimeout> | null = null;
  /** Only what a person picked; otherwise the server goes by the preferences. */
  #audioChoice: AudioTrack | null = null;
  #subtitleChoice: { track: SubtitleTrack | null } | null = null;
  #brokenCodecs = new Set<string>();
  #retriedAt = -Infinity;
  /** The browser put the page away; it may come back from its cache. */
  #parted = false;
  #destroyed = false;
  #traffic = new Traffic();
  #stops = 0;
  #pausedReports = 0;
  #frame = 0;
  #cleanup: (() => void)[] = [];

  constructor(video: HTMLVideoElement, still: HTMLCanvasElement, request: PlayRequest, prefs: OwnPreferences | null) {
    this.#video = video;
    this.#still = still;
    this.request = request;
    this.#prefs = prefs;
    this.#restoreVolume();
    this.#listen();
    void this.#open(request.startSecs);
  }

  get stream(): StreamInfo | null {
    return this.session?.stream ?? null;
  }

  /** Another episode or another source of the same title. */
  play(request: PlayRequest): void {
    this.report();
    const sameVideo = request.videoId === this.request.videoId;
    this.request = request;
    this.#wantsPlay = true;
    this.#brokenCodecs.clear();
    this.#retriedAt = -Infinity;
    if (!sameVideo) {
      // Its chapters, tracks and next episode must not be taken for those of the new video.
      this.session = null;
      this.#placed = false;
      this.#traffic = new Traffic();
      this.#stops = 0;
      this.bufferedTo = 0;
      this.time = request.startSecs ?? 0;
      this.duration = 0;
    }
    void this.#open(request.startSecs);
  }

  retry(): void {
    this.#wantsPlay = true;
    void this.#open(this.place);
  }

  toggle(): void {
    if (this.problem) return;
    if (this.#wantsPlay && !this.blocked) this.pause();
    else this.resume();
  }

  resume(): void {
    this.#wantsPlay = true;
    if (this.opening || this.problem) return;
    if (this.#slot.id) void this.#start();
    else void this.#open(this.place);
  }

  pause(): void {
    this.#wantsPlay = false;
    this.paused = true;
    this.#video.pause();
  }

  /** `target` in title time. */
  seek(target: number): void {
    if (!this.#placed) return;
    const end = this.duration > 0 ? this.duration - 1 : target;
    const to = Math.max(0, Math.min(target, end));
    this.time = to;
    this.ended = false;
    this.#target = to;
    this.#dropPendingSeek();
    if (!this.opening && this.#reaches(to)) {
      this.#video.currentTime = to - this.#offset;
      return;
    }
    // Several steps in a row (held arrow key) end in one new session.
    this.#settle = setTimeout(() => {
      this.#settle = null;
      void this.#open(to);
    }, SEEK_SETTLE_MS);
  }

  skip(delta: number): void {
    this.seek((this.#target ?? this.time) + delta);
  }

  setAudio(index: number): void {
    this.#audioChoice = this.session?.audioTracks.find((t) => t.index === index) ?? null;
    if (index === this.session?.audioIndex) return;
    void this.#open(this.place);
  }

  setMaxHeight(height: number | null): void {
    if (height === this.maxHeight) return;
    this.maxHeight = height;
    void this.#open(this.place);
  }

  setSubtitle(track: SubtitleTrack | null): void {
    this.#subtitleChoice = { track };
    this.#showSubtitle(track);
  }

  setVolume(volume: number): void {
    this.#video.volume = Math.max(0, Math.min(1, volume));
    this.#video.muted = false;
  }

  toggleMute(): void {
    if (this.#video.muted || this.#video.volume === 0) this.setVolume(this.#video.volume || 0.5);
    else this.#video.muted = true;
  }

  measure(): PlayerStats {
    const video = this.#video;
    const { totalVideoFrames, droppedVideoFrames } = video.getVideoPlaybackQuality();
    this.#measureBuffer();
    const ready = this.#attachment?.readyTo() ?? null;
    return {
      traffic: this.#traffic,
      aheadSecs: Math.max(0, this.bufferedTo - this.time),
      readySecs: ready === null ? null : Math.max(0, ready - video.currentTime),
      stops: this.#stops,
      width: video.videoWidth,
      height: video.videoHeight,
      frames: totalVideoFrames,
      dropped: droppedVideoFrames,
      isPaused: this.paused
    };
  }

  /** Tells the server the position; also keeps the session alive. */
  report(): void {
    const { id } = this.#slot;
    if (!id || !this.#started) return;
    playbackApi
      .progress(id, { positionSecs: this.#position(), durationSecs: this.duration, paused: this.paused })
      .catch((err: unknown) => {
        // The server let the session go (long pause, restart): opened again when playing goes on.
        if (!(err instanceof ApiError && err.status === 404) || this.#slot.id !== id) return;
        this.#slot.forget();
        if (!this.paused) void this.#open(this.place);
      });
  }

  destroy(): void {
    this.report();
    this.#destroyed = true;
    this.#turn += 1;
    this.#dropPendingSeek();
    cancelAnimationFrame(this.#frame);
    for (const off of this.#cleanup) off();
    this.subtitles.clear();
    this.#attachment?.detach();
    this.#attachment = null;
    this.#slot.leave();
  }

  get #offset(): number {
    return this.session?.offsetSecs ?? 0;
  }

  #position(): number {
    return this.#target ?? this.time;
  }

  /** Where a new session of this video begins; null leaves it to the server. */
  get place(): number | null {
    return this.#placed ? this.#position() : this.request.startSecs;
  }

  #reaches(to: number): boolean {
    if (!this.#attachment || !this.#slot.id) return false;
    return to >= this.#offset && this.#attachment.reaches(to - this.#offset);
  }

  #dropPendingSeek(): void {
    if (this.#settle) clearTimeout(this.#settle);
    this.#settle = null;
  }

  /** Index of the chosen audio, if the file of the request is known; otherwise the server picks. */
  #audioIndex(): number | null {
    const known = this.session;
    if (!known || !this.#audioChoice || known.stream.id !== this.request.streamId) return null;
    return matchAudio(known.audioTracks, this.#audioChoice, known.audioIndex, languageCode)?.index ?? null;
  }

  /** Copies the current picture over the media element until the next session shows its own. */
  #freeze(): void {
    const { videoWidth, videoHeight } = this.#video;
    if (this.#video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA || videoWidth === 0) return;
    this.#still.width = videoWidth;
    this.#still.height = videoHeight;
    this.#still.getContext('2d')?.drawImage(this.#video, 0, 0);
    this.#still.hidden = false;
  }

  async #open(start: number | null, again: { stream?: StreamInfo } = {}): Promise<void> {
    // A late click must not open a session nobody would close.
    if (this.#destroyed) return;
    const turn = ++this.#turn;
    this.#dropPendingSeek();
    this.opening = true;
    this.problem = null;
    this.ended = false;
    this.blocked = false;
    this.stalled = false;
    this.#started = false;
    this.#target = start;
    if (start !== null) this.time = start;
    this.#freeze();
    this.subtitles.clear();
    this.#attachment?.detach();
    this.#attachment = null;
    const { request } = this;
    const audioIndex = this.#audioIndex();
    try {
      const session = await this.#slot.open({
        ...request,
        streamId: again.stream?.id ?? request.streamId,
        startSecs: start,
        audioIndex,
        maxHeight: this.maxHeight,
        capabilities: clientCapabilities(this.#brokenCodecs)
      });
      if (!session || turn !== this.#turn) return;
      this.#know(session);
      const wanted = this.#audioIndex();
      // Only now the tracks of this file are known: the server picked another language.
      if (audioIndex === null && wanted !== null && wanted !== session.audioIndex) return this.#open(session.startSecs);
      await this.#attach(session, turn);
    } catch (err) {
      if (turn !== this.#turn) return;
      const lost = this.stream?.id === request.streamId ? this.stream : null;
      if (err instanceof ApiError && err.code === 'stream_expired' && lost && !again.stream) {
        const same = await this.#findAgain(lost);
        if (turn !== this.#turn) return;
        if (same) return this.#open(start, { stream: same });
      }
      this.#fail(problemOf(err));
    }
  }

  /** Ids of sources only live as long as the list on the server: look up the same file again. */
  async #findAgain(stream: StreamInfo): Promise<StreamInfo | null> {
    const { kind, titleId, videoId } = this.request;
    const list = await browseApi.streams(kind, titleId, videoId).catch(() => null);
    return (
      list?.items.find(
        (s) => s.origin === stream.origin && s.filename === stream.filename && s.sizeBytes === stream.sizeBytes
      ) ?? null
    );
  }

  #know(session: PlaybackSession): void {
    this.session = session;
    // From now on this exact source is meant, whatever the server picked it by.
    this.request = { ...this.request, streamId: session.stream.id, bingeGroup: session.stream.bingeGroup };
    this.duration = session.durationSecs ?? 0;
    this.bufferedTo = 0;
    this.#placed = true;
    this.time = this.#target = session.startSecs;
  }

  async #attach(session: PlaybackSession, turn: number): Promise<void> {
    const attachment = await attach(this.#video, session, session.startSecs - session.offsetSecs, (why) => {
      if (turn === this.#turn) this.#broke(why);
    }, this.#traffic);
    if (turn !== this.#turn) {
      attachment.detach();
      return;
    }
    this.#attachment = attachment;
    this.opening = false;
    this.#pickSubtitle(session);
    if (this.#wantsPlay) await this.#start();
  }

  async #start(): Promise<void> {
    this.paused = false;
    this.blocked = false;
    try {
      await this.#video.play();
    } catch (err) {
      if (err instanceof DOMException && err.name === 'NotAllowedError') {
        this.blocked = true;
        this.paused = true;
      }
    }
  }

  #fail(problem: PlayerProblem): void {
    this.opening = false;
    this.problem = problem;
    this.paused = true;
    this.subtitles.clear();
    this.#attachment?.detach();
    this.#attachment = null;
    this.#slot.leave();
  }

  /** The media element gave up: one quiet new attempt, then the person decides. */
  #broke(why: MediaFailure): void {
    const codec = this.session?.videoCodec;
    const now = performance.now();
    if (now - this.#retriedAt < 60_000) {
      this.#fail({
        code: why === 'network' ? 'network' : 'source_unplayable',
        title: why === 'network' ? 'The connection was lost' : PROBLEMS.source_unplayable!,
        detail:
          why === 'network'
            ? 'The server stopped sending the video. Try again, or choose another source.'
            : why === 'source'
              ? 'The server could not read the video any further. Another source may work.'
              : 'Your browser could not read the video. Another source may work.'
      });
      return;
    }
    this.#retriedAt = now;
    // The browser promised this codec and failed: have it converted.
    if (why === 'decode' && codec) this.#brokenCodecs.add(codec);
    void this.#open(this.place);
  }

  #pickSubtitle(session: PlaybackSession): void {
    const choice = this.#subtitleChoice;
    if (choice) {
      this.#showSubtitle(choice.track && matchSubtitle(session.subtitles, choice.track, languageCode));
      return;
    }
    if (!this.#prefs) return;
    const audio = session.audioTracks.find((t) => t.index === session.audioIndex) ?? null;
    this.#showSubtitle(initialSubtitle(session.subtitles, audio, wishesOf(this.#prefs), languageCode));
  }

  #showSubtitle(track: SubtitleTrack | null): void {
    if (!this.session || !this.#slot.id) return;
    this.subtitles.select(this.session, track);
  }

  #restoreVolume(): void {
    const saved = Number(localStorage.getItem(VOLUME_KEY) ?? 1);
    if (saved >= 0 && saved <= 1) this.#video.volume = saved;
    this.volume = this.#video.volume;
  }

  #listen(): void {
    const video = this.#video;
    const on = (target: EventTarget, name: string, run: () => void): void => {
      target.addEventListener(name, run);
      this.#cleanup.push(() => target.removeEventListener(name, run));
    };
    on(video, 'timeupdate', () => {
      if (this.opening || video.seeking || this.#settle || !this.#started) return;
      this.#target = null;
      this.time = this.#offset + video.currentTime;
    });
    on(video, 'progress', () => this.#measureBuffer());
    on(video, 'seeked', () => {
      this.stalled = false;
      if (!this.#settle && !this.opening) this.#target = null;
      this.#measureBuffer();
    });
    on(video, 'durationchange', () => {
      const known = this.session?.durationSecs;
      if (!known && this.session?.mode === 'direct' && Number.isFinite(video.duration)) this.duration = video.duration;
    });
    on(video, 'waiting', () => {
      this.stalled = true;
      if (this.#started && !video.seeking && !video.ended) this.#stops += 1;
    });
    on(video, 'canplay', () => (this.stalled = false));
    on(video, 'loadeddata', () => {
      this.seen = true;
      if (!this.#wantsPlay) this.#still.hidden = true;
    });
    on(video, 'playing', () => {
      this.stalled = false;
      this.paused = false;
      this.#started = true;
      this.#pausedReports = 0;
      this.#still.hidden = true;
    });
    on(video, 'play', () => {
      this.#wantsPlay = true;
      this.paused = false;
    });
    on(video, 'pause', () => {
      // Also fired while a session is exchanged or at the end; only a real pause counts.
      if (this.opening || video.ended || !this.#attachment) return;
      this.#wantsPlay = false;
      this.paused = true;
      this.report();
    });
    on(video, 'ended', () => {
      this.ended = true;
      this.paused = true;
      this.#wantsPlay = false;
      if (this.duration > 0) this.time = this.duration;
      this.report();
    });
    on(video, 'volumechange', () => {
      this.volume = video.volume;
      this.muted = video.muted;
      localStorage.setItem(VOLUME_KEY, String(video.volume));
    });
    on(document, 'visibilitychange', () => {
      if (document.hidden) this.report();
    });
    on(window, 'pagehide', () => {
      this.report();
      this.#parted = true;
      this.#turn += 1;
      this.#dropPendingSeek();
      this.#slot.leave();
    });
    on(window, 'pageshow', () => {
      if (!this.#parted) return;
      this.#parted = false;
      if (this.problem) return;
      this.pause();
      void this.#open(this.place);
    });
    const timer = setInterval(() => {
      if (!this.paused) this.report();
      else if (++this.#pausedReports % PAUSED_REPORT_EVERY === 0 && this.#pausedReports <= PAUSED_REPORTS_MAX) this.report();
    }, REPORT_MS);
    this.#cleanup.push(() => clearInterval(timer));
    const frame = (): void => {
      if (this.subtitles.track) this.subtitles.tick(video.currentTime);
      this.#frame = requestAnimationFrame(frame);
    };
    frame();
  }

  #measureBuffer(): void {
    const { buffered, currentTime } = this.#video;
    for (let i = 0; i < buffered.length; i++) {
      if (buffered.start(i) <= currentTime + 0.5 && buffered.end(i) >= currentTime) {
        this.bufferedTo = this.#offset + buffered.end(i);
        return;
      }
    }
  }
}
