import { ApiError, errorMessage } from '@aelytud/kronos-ui';

/**
 * One request of a view with all its states: first load (`loading`), refresh (`busy` with data),
 * failed without data (`error`) and failed refresh (`error` with the old data still there).
 */
export class Resource<T> {
  data = $state.raw<T | null>(null);
  error = $state<string | null>(null);
  code = $state<string | null>(null);
  busy = $state(false);
  #run = 0;

  get loading(): boolean {
    return this.data === null && this.error === null;
  }

  async load(fetcher: () => Promise<T>): Promise<void> {
    const run = ++this.#run;
    this.busy = true;
    try {
      const data = await fetcher();
      if (run !== this.#run) return;
      this.data = data;
      this.error = this.code = null;
    } catch (err) {
      if (run !== this.#run) return;
      this.error = errorMessage(err);
      this.code = err instanceof ApiError ? err.code : null;
    } finally {
      if (run === this.#run) this.busy = false;
    }
  }

  /** Forget everything, e.g. when the page now shows something else. */
  reset(): void {
    this.#run += 1;
    this.data = null;
    this.error = this.code = null;
    this.busy = false;
  }
}
