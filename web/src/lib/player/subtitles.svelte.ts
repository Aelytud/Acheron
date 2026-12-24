import { playbackApi } from '$lib/api/playback.js';
import type { PlaybackSession, SubtitleTrack } from '$lib/types/playback.js';
import { cuesAt, parseVtt, type Cue } from './vtt.js';

const REFRESH_MS = 12_000;
/** Last line of a file the server has finished. */
const COMPLETE = 'NOTE complete';

/**
 * The text of one subtitle track. The server extracts it while the session runs, so the file is
 * read again until it is marked as complete. Times are those of the media element.
 */
export class Subtitles {
  track = $state.raw<SubtitleTrack | null>(null);
  shown = $state.raw<Cue[]>([]);
  failed = $state(false);
  cues: Cue[] = [];
  #text = '';
  #timer: ReturnType<typeof setInterval> | null = null;
  #abort: AbortController | null = null;

  select(session: PlaybackSession, track: SubtitleTrack | null): void {
    this.clear();
    this.track = track;
    if (!track) return;
    const abort = (this.#abort = new AbortController());
    const refresh = async (): Promise<void> => {
      try {
        const text = await playbackApi.subtitles(session.id, track.id, abort.signal);
        if (abort.signal.aborted) return;
        this.failed = false;
        if (text !== this.#text) this.cues = parseVtt(text);
        this.#text = text;
        if (text.trimEnd().endsWith(COMPLETE)) this.#stop();
      } catch {
        // The film goes on without them; the next round tries again.
        if (!abort.signal.aborted) this.failed = true;
      }
    };
    void refresh();
    this.#timer = setInterval(() => void refresh(), REFRESH_MS);
  }

  /** Called for every frame: only a change of the visible lines touches the page. */
  tick(time: number): void {
    const now = cuesAt(this.cues, time);
    if (now.length !== this.shown.length || now.some((c, i) => c !== this.shown[i])) this.shown = now;
  }

  clear(): void {
    this.#stop();
    this.#abort?.abort();
    this.#abort = null;
    this.cues = [];
    this.#text = '';
    this.shown = [];
    this.track = null;
    this.failed = false;
  }

  #stop(): void {
    if (this.#timer) clearInterval(this.#timer);
    this.#timer = null;
  }
}
