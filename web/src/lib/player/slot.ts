/*
 * The one playback session this player may hold on the server. No imports with side effects, so it
 * is tested in plain node.
 */
import type { OpenPlayback, PlaybackSession } from '../types/playback.js';

export interface SessionApi {
  open: (order: OpenPlayback, signal: AbortSignal) => Promise<PlaybackSession>;
  close: (id: string) => Promise<unknown>;
}

/** Waits before asking a busy server again. Its slots are free a moment after a session was closed. */
const BUSY_RETRY_MS = [250, 500, 1000, 1500, 1750];

const sleep = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));

const isBusy = (err: unknown): boolean => (err as { code?: unknown } | null)?.code === 'too_many_sessions';

/**
 * Opening replaces whatever was open or still on its way: the server converts only a few videos at
 * a time, so nothing may stay behind there.
 */
export class SessionSlot {
  #api: SessionApi;
  #wait: (ms: number) => Promise<void>;
  #id: string | null = null;
  #opening: AbortController | null = null;
  #closing: Promise<unknown> = Promise.resolve();

  constructor(api: SessionApi, wait = sleep) {
    this.#api = api;
    this.#wait = wait;
  }

  /** Session the server holds for this player. */
  get id(): string | null {
    return this.#id;
  }

  /** null = something newer took over, or the player was left. */
  async open(order: OpenPlayback): Promise<PlaybackSession | null> {
    this.leave();
    const { signal } = (this.#opening = new AbortController());
    await this.#closing;
    for (let attempt = 0; !signal.aborted; attempt++) {
      try {
        const session = await this.#api.open(order, signal);
        if (signal.aborted) {
          this.#close(session.id);
          return null;
        }
        this.#id = session.id;
        return session;
      } catch (err) {
        if (signal.aborted) return null;
        const pause = BUSY_RETRY_MS[attempt];
        if (!isBusy(err) || pause === undefined) throw err;
        await this.#wait(pause);
      }
    }
    return null;
  }

  /** Gives up the session, also one that is still being opened. */
  leave(): void {
    this.#opening?.abort();
    this.#opening = null;
    if (this.#id) this.#close(this.#id);
    this.#id = null;
  }

  /** The server has dropped the session by itself. */
  forget(): void {
    this.#id = null;
  }

  #close(id: string): void {
    const closed = this.#api.close(id).catch(() => undefined);
    this.#closing = Promise.all([this.#closing, closed]);
  }
}
