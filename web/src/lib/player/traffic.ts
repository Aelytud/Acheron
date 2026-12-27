/** What came over the network for one video, also when it was loaded in several sessions. */
export class Traffic {
  bytes = 0;
  /** Seconds of the title in these bytes. */
  secs = 0;
  /** From the question to the first byte, of the newest part. */
  waitMs: number | null = null;
  /** The newest parts; one alone says little. */
  #last: { bytes: number; ms: number }[] = [];

  /** Times in milliseconds: asked, first byte, last byte. */
  add(part: { bytes: number; secs: number; asked: number; first: number; end: number }): void {
    this.bytes += part.bytes;
    this.secs += part.secs;
    this.waitMs = Math.max(0, part.first - part.asked);
    this.#last = [...this.#last, { bytes: part.bytes, ms: Math.max(0, part.end - part.first) }].slice(-5);
  }

  /** Bits per second while something is loading; waiting for the server does not count. */
  get speed(): number | null {
    const ms = this.#last.reduce((sum, p) => sum + p.ms, 0);
    return ms > 0 ? (this.#last.reduce((sum, p) => sum + p.bytes, 0) * 8000) / ms : null;
  }

  /** Bits per second of the title itself. */
  get rate(): number | null {
    return this.secs > 0 ? (this.bytes * 8) / this.secs : null;
  }
}

/** Counted in the way of connections: 1000, not 1024. */
export function bitrate(bits: number): string {
  const mega = bits / 1e6;
  return mega >= 1 ? `${mega.toFixed(mega < 100 ? 1 : 0)} Mbit/s` : `${Math.round(bits / 1000)} kbit/s`;
}
